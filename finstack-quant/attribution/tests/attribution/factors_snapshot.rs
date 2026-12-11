//! Tests for the surrounding crate component and its documented behavior.
//!
use finstack_quant_attribution::{MarketRestoreFlags, MarketSnapshot};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{
    BaseCorrelationCurve, DiscountCurve, ForwardCurve, HazardCurve, InflationCurve,
};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::fx::{FxConversionPolicy, FxMatrix, FxProvider};
use std::sync::Arc;
use time::macros::date;

struct StaticFxProvider;

impl FxProvider for StaticFxProvider {
    fn rate(
        &self,
        from: Currency,
        to: Currency,
        _on: Date,
        _policy: FxConversionPolicy,
    ) -> finstack_quant_core::Result<f64> {
        match (from, to) {
            (a, b) if a == b => Ok(1.0),
            (Currency::USD, Currency::EUR) => Ok(0.9),
            (Currency::EUR, Currency::USD) => Ok(1.0 / 0.9),
            _ => Ok(1.0),
        }
    }
}

fn sample_fx_matrix() -> FxMatrix {
    FxMatrix::new(Arc::new(StaticFxProvider), None)
}

#[test]
fn restoring_credit_curves_preserves_complete_canonical_index_dependencies() {
    use finstack_quant_core::market_data::term_structures::CreditIndexData;
    use std::collections::BTreeMap;

    let as_of = date!(2025 - 01 - 01);
    let hazard = |id: &str, rate| {
        Arc::new(
            HazardCurve::builder(id)
                .base_date(as_of)
                .recovery_rate(0.4)
                .knots([(5.0, rate)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .build()
                .expect("hazard"),
        )
    };
    let index_hazard = hazard("INDEX-HAZ", 0.1);
    let issuer_hazard = hazard("ISSUER-HAZ", 0.2);
    let correlation = Arc::new(
        BaseCorrelationCurve::builder("CORR")
            .knots([(3.0, 0.2), (100.0, 0.3)])
            .build()
            .expect("correlation"),
    );
    let index = CreditIndexData::builder()
        .num_constituents(1)
        .recovery_rate(0.4)
        .index_credit_curve(Arc::clone(&index_hazard))
        .base_correlation_curve(Arc::clone(&correlation))
        .issuer_curves(BTreeMap::from([(
            "ISSUER".to_owned(),
            Arc::clone(&issuer_hazard),
        )]))
        .build()
        .expect("index");
    let current = MarketContext::new()
        .insert(index_hazard)
        .expect("insert market curve")
        .insert(issuer_hazard)
        .expect("insert market curve")
        .insert(correlation)
        .expect("insert market curve")
        .insert_credit_index("INDEX", index)
        .expect("canonical index");
    let source = MarketContext::new()
        .insert(hazard("INDEX-HAZ", 0.02))
        .expect("insert market curve")
        .insert(hazard("ISSUER-HAZ", 0.03))
        .expect("insert market curve")
        .insert(
            BaseCorrelationCurve::builder("CORR")
                .knots([(3.0, 0.25), (100.0, 0.35)])
                .build()
                .expect("replacement correlation"),
        )
        .expect("insert market curve");
    let flags = MarketRestoreFlags::HAZARD | MarketRestoreFlags::CORRELATION;
    let snapshot = MarketSnapshot::extract(&source, flags);
    let restored = MarketSnapshot::restore_market(&current, &snapshot, flags)
        .expect("restore_market should succeed");
    let index = restored
        .get_credit_index("INDEX")
        .expect("index survives curve replacement");
    assert!(Arc::ptr_eq(
        index.index_credit_curve(),
        &restored.get_hazard("INDEX-HAZ").expect("restored hazard"),
    ));
    assert!(Arc::ptr_eq(
        index.base_correlation_curve(),
        &restored
            .get_base_correlation("CORR")
            .expect("restored correlation"),
    ));
    assert!(Arc::ptr_eq(
        &index.issuer_credit_curves().expect("issuer curves")["ISSUER"],
        &restored.get_hazard("ISSUER-HAZ").expect("restored issuer"),
    ));
    assert!((index.index_credit_curve().sp(5.0).expect("sp") - (-0.1_f64).exp()).abs() < 1e-14);
    let json = serde_json::to_string(&restored).expect("consistent restored snapshot");
    let _: MarketContext = serde_json::from_str(&json).expect("restored market roundtrip");

    // A snapshot lacking the index's curves: they exist only in the current
    // market, so they keep their current state instead of failing the
    // restore on a dangling index reference.
    let missing = MarketSnapshot::extract(&MarketContext::new(), MarketRestoreFlags::HAZARD);
    let kept = MarketSnapshot::restore_market(&current, &missing, MarketRestoreFlags::HAZARD)
        .expect("index members absent from the snapshot are kept");
    assert!(Arc::ptr_eq(
        &kept.get_hazard("INDEX-HAZ").expect("kept index hazard"),
        &current
            .get_hazard("INDEX-HAZ")
            .expect("current index hazard"),
    ));
    assert!(kept.get_credit_index("INDEX").is_ok());
}

fn create_test_discount_curve(id: &str, base_date: Date) -> DiscountCurve {
    DiscountCurve::builder(id)
        .base_date(base_date)
        .knots(vec![(0.0, 1.0), (1.0, 0.98), (5.0, 0.90)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("DiscountCurve builder should succeed with valid test data")
}

fn create_test_forward_curve(id: &str, base_date: Date) -> ForwardCurve {
    ForwardCurve::builder(id)
        .base_date(base_date)
        .knots(vec![
            (0.0, 1.0),
            (1.0, (-0.025_f64).exp()),
            (5.0, (-0.15_f64).exp()),
        ])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("ForwardCurve builder should succeed with valid test data")
}

fn create_test_hazard_curve(id: &str, base_date: Date) -> HazardCurve {
    HazardCurve::builder(id)
        .base_date(base_date)
        .knots(vec![(1.0, 0.0055), (5.0, 0.0060)])
        .recovery_rate(0.40)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .expect("HazardCurve builder should succeed with valid test data")
}

fn create_test_inflation_curve(id: &str, _base_date: Date) -> InflationCurve {
    InflationCurve::builder(id)
        .base_date(_base_date)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .knots(vec![(0.0, 100.0), (1.0, 102.0), (5.0, 110.0)])
        .build()
        .expect("InflationCurve builder should succeed with valid test data")
}

fn create_test_base_correlation_curve(id: &str, _base_date: Date) -> BaseCorrelationCurve {
    BaseCorrelationCurve::builder(id)
        .knots(vec![
            (0.03, 0.30),
            (0.07, 0.40),
            (0.10, 0.50),
            (0.15, 0.60),
            (0.30, 0.70),
        ])
        .build()
        .expect("BaseCorrelationCurve builder should succeed with valid test data")
}

#[test]
fn test_extract_and_restore_rates_curves() {
    let base_date = date!(2025 - 01 - 15);
    let market = MarketContext::new()
        .insert(create_test_discount_curve("USD-OIS", base_date))
        .expect("insert market curve")
        .insert(create_test_discount_curve("EUR-OIS", base_date))
        .expect("insert market curve");

    let snapshot = MarketSnapshot::extract(&market, MarketRestoreFlags::RATES);
    assert_eq!(snapshot.discount_curves.len(), 2);

    let restored =
        MarketSnapshot::restore_market(&MarketContext::new(), &snapshot, MarketRestoreFlags::RATES)
            .expect("restore_market should succeed");

    assert!(restored.get_discount("USD-OIS").is_ok());
    assert!(restored.get_discount("EUR-OIS").is_ok());
}

#[test]
fn test_market_restore_flags_individual() {
    assert_ne!(MarketRestoreFlags::DISCOUNT, MarketRestoreFlags::FORWARD);
    assert_ne!(MarketRestoreFlags::DISCOUNT, MarketRestoreFlags::HAZARD);
    assert_ne!(MarketRestoreFlags::HAZARD, MarketRestoreFlags::INFLATION);
    assert_ne!(
        MarketRestoreFlags::INFLATION,
        MarketRestoreFlags::CORRELATION
    );
}

#[test]
fn test_market_restore_flags_union() {
    let discount_forward = MarketRestoreFlags::DISCOUNT | MarketRestoreFlags::FORWARD;
    assert!(discount_forward.contains(MarketRestoreFlags::DISCOUNT));
    assert!(discount_forward.contains(MarketRestoreFlags::FORWARD));
    assert!(!discount_forward.contains(MarketRestoreFlags::HAZARD));
    assert_eq!(MarketRestoreFlags::RATES, discount_forward);
}

#[test]
fn test_market_restore_flags_all_and_empty() {
    let all = MarketRestoreFlags::all();
    assert!(all.contains(MarketRestoreFlags::DISCOUNT));
    assert!(all.contains(MarketRestoreFlags::FORWARD));
    assert!(all.contains(MarketRestoreFlags::HAZARD));
    assert!(all.contains(MarketRestoreFlags::INFLATION));
    assert!(all.contains(MarketRestoreFlags::CORRELATION));
    assert!(all.contains(MarketRestoreFlags::RATES));

    let empty = MarketRestoreFlags::empty();
    assert!(!empty.contains(MarketRestoreFlags::DISCOUNT));
    assert!(!empty.contains(MarketRestoreFlags::FORWARD));
}

#[test]
fn test_market_snapshot_extract_single_discount() {
    let base_date = date!(2025 - 01 - 15);
    let market = MarketContext::new()
        .insert(create_test_discount_curve("USD-OIS", base_date))
        .expect("insert market curve")
        .insert(create_test_forward_curve("USD-SOFR", base_date))
        .expect("insert market curve")
        .insert(create_test_hazard_curve("CORP-A", base_date))
        .expect("insert market curve");

    let snapshot = MarketSnapshot::extract(&market, MarketRestoreFlags::DISCOUNT);

    assert_eq!(snapshot.discount_curves.len(), 1);
    assert!(snapshot.discount_curves.contains_key("USD-OIS"));
    assert!(snapshot.forward_curves.is_empty());
    assert!(snapshot.hazard_curves.is_empty());
}

#[test]
fn test_market_snapshot_extract_all_curve_types() {
    let base_date = date!(2025 - 01 - 15);
    let market = MarketContext::new()
        .insert(create_test_discount_curve("USD-OIS", base_date))
        .expect("insert market curve")
        .insert(create_test_forward_curve("USD-SOFR", base_date))
        .expect("insert market curve")
        .insert(create_test_hazard_curve("CORP-A", base_date))
        .expect("insert market curve")
        .insert(create_test_inflation_curve("US-CPI", base_date))
        .expect("insert market curve")
        .insert(create_test_base_correlation_curve("CDX-IG", base_date))
        .expect("insert market curve");

    let snapshot = MarketSnapshot::extract(&market, MarketRestoreFlags::all());

    assert_eq!(snapshot.discount_curves.len(), 1);
    assert_eq!(snapshot.forward_curves.len(), 1);
    assert_eq!(snapshot.hazard_curves.len(), 1);
    assert_eq!(snapshot.inflation_curves.len(), 1);
    assert_eq!(snapshot.base_correlation_curves.len(), 1);
}

#[test]
fn test_market_snapshot_extract_empty_flags_and_empty_market() {
    let base_date = date!(2025 - 01 - 15);
    let market = MarketContext::new()
        .insert(create_test_discount_curve("USD-OIS", base_date))
        .expect("insert market curve");

    let snapshot = MarketSnapshot::extract(&market, MarketRestoreFlags::empty());
    assert!(snapshot.discount_curves.is_empty());

    let empty_snap = MarketSnapshot::extract(&MarketContext::new(), MarketRestoreFlags::all());
    assert!(empty_snap.discount_curves.is_empty());
}

#[test]
fn test_restore_market_unified_discount_only() {
    let base_date = date!(2025 - 01 - 15);
    let current_market = MarketContext::new()
        .insert(create_test_discount_curve("USD-OIS", base_date))
        .expect("insert market curve")
        .insert(create_test_forward_curve("USD-SOFR", base_date))
        .expect("insert market curve")
        .insert(create_test_hazard_curve("CORP-A", base_date))
        .expect("insert market curve");

    let snapshot = MarketSnapshot {
        discount_curves: vec![(
            "EUR-OIS".into(),
            Arc::new(create_test_discount_curve("EUR-OIS", base_date)),
        )]
        .into_iter()
        .collect(),
        ..Default::default()
    };

    let restored =
        MarketSnapshot::restore_market(&current_market, &snapshot, MarketRestoreFlags::DISCOUNT)
            .expect("restore_market should succeed");

    assert!(restored.get_discount("EUR-OIS").is_ok());
    assert!(restored.get_discount("USD-OIS").is_err());
    assert!(restored.get_forward("USD-SOFR").is_ok());
    assert!(restored.get_hazard("CORP-A").is_ok());
}

#[test]
fn test_restore_market_unified_rates() {
    let base_date = date!(2025 - 01 - 15);
    let current_market = MarketContext::new()
        .insert(create_test_discount_curve("USD-OIS", base_date))
        .expect("insert market curve")
        .insert(create_test_forward_curve("USD-SOFR", base_date))
        .expect("insert market curve")
        .insert(create_test_hazard_curve("CORP-A", base_date))
        .expect("insert market curve");

    let snapshot = MarketSnapshot {
        discount_curves: vec![(
            "EUR-OIS".into(),
            Arc::new(create_test_discount_curve("EUR-OIS", base_date)),
        )]
        .into_iter()
        .collect(),
        forward_curves: vec![(
            "EUR-ESTR".into(),
            Arc::new(create_test_forward_curve("EUR-ESTR", base_date)),
        )]
        .into_iter()
        .collect(),
        ..Default::default()
    };

    let restored =
        MarketSnapshot::restore_market(&current_market, &snapshot, MarketRestoreFlags::RATES)
            .expect("restore_market should succeed");

    assert!(restored.get_discount("EUR-OIS").is_ok());
    assert!(restored.get_forward("EUR-ESTR").is_ok());
    assert!(restored.get_discount("USD-OIS").is_err());
    assert!(restored.get_hazard("CORP-A").is_ok());
}

#[test]
fn test_restore_market_empty_snapshot_and_empty_market() {
    let base_date = date!(2025 - 01 - 15);
    let market = MarketContext::new()
        .insert(create_test_discount_curve("USD-OIS", base_date))
        .expect("insert market curve");

    let restored = MarketSnapshot::restore_market(
        &market,
        &MarketSnapshot::default(),
        MarketRestoreFlags::RATES,
    )
    .expect("restore_market should succeed");
    assert!(restored.get_discount("USD-OIS").is_err());

    let snapshot = MarketSnapshot {
        discount_curves: vec![(
            "USD-OIS".into(),
            Arc::new(create_test_discount_curve("USD-OIS", base_date)),
        )]
        .into_iter()
        .collect(),
        ..Default::default()
    };
    let restored2 =
        MarketSnapshot::restore_market(&MarketContext::new(), &snapshot, MarketRestoreFlags::RATES)
            .expect("restore_market should succeed");
    assert!(restored2.get_discount("USD-OIS").is_ok());
}

#[test]
fn test_restore_equivalence_mixed_curve_types() {
    let base_date = date!(2025 - 01 - 15);

    let market = MarketContext::new()
        .insert(create_test_discount_curve("USD-OIS", base_date))
        .expect("insert market curve")
        .insert(create_test_discount_curve("EUR-OIS", base_date))
        .expect("insert market curve")
        .insert(create_test_forward_curve("USD-SOFR", base_date))
        .expect("insert market curve")
        .insert(create_test_hazard_curve("CORP-A", base_date))
        .expect("insert market curve")
        .insert(create_test_inflation_curve("US-CPI", base_date))
        .expect("insert market curve")
        .insert(create_test_base_correlation_curve("CDX-IG", base_date))
        .expect("insert market curve");

    let rates_snap = MarketSnapshot::extract(&market, MarketRestoreFlags::RATES);
    let credit_snap = MarketSnapshot::extract(&market, MarketRestoreFlags::HAZARD);
    let inflation_snap = MarketSnapshot::extract(&market, MarketRestoreFlags::INFLATION);
    let corr_snap = MarketSnapshot::extract(&market, MarketRestoreFlags::CORRELATION);

    let target = MarketContext::new()
        .insert(create_test_discount_curve("GBP-OIS", base_date))
        .expect("insert market curve")
        .insert(create_test_hazard_curve("CORP-B", base_date))
        .expect("insert market curve");

    let after_rates =
        MarketSnapshot::restore_market(&target, &rates_snap, MarketRestoreFlags::RATES)
            .expect("restore_market should succeed");
    assert!(after_rates.get_hazard("CORP-B").is_ok());

    let after_credit =
        MarketSnapshot::restore_market(&after_rates, &credit_snap, MarketRestoreFlags::HAZARD)
            .expect("restore_market should succeed");
    assert!(after_credit.get_discount("USD-OIS").is_ok());
    assert!(after_credit.get_hazard("CORP-A").is_ok());

    let after_inflation = MarketSnapshot::restore_market(
        &after_credit,
        &inflation_snap,
        MarketRestoreFlags::INFLATION,
    )
    .expect("restore_market should succeed");
    assert!(after_inflation.get_inflation_curve("US-CPI").is_ok());

    let final_market = MarketSnapshot::restore_market(
        &after_inflation,
        &corr_snap,
        MarketRestoreFlags::CORRELATION,
    )
    .expect("restore_market should succeed");
    assert!(final_market.get_base_correlation("CDX-IG").is_ok());
    assert!(final_market.get_discount("GBP-OIS").is_err());
}

#[test]
fn test_combined_restore_matches_stacked_restore_for_cross_factor_flags() {
    let base_date = date!(2025 - 01 - 15);
    let market_t0 = MarketContext::new()
        .insert(create_test_discount_curve("USD-OIS", base_date))
        .expect("insert market curve")
        .insert(create_test_forward_curve("USD-SOFR", base_date))
        .expect("insert market curve")
        .insert(create_test_hazard_curve("CORP-A", base_date))
        .expect("insert market curve")
        .insert_fx(sample_fx_matrix());

    let market_t1 = MarketContext::new()
        .insert(create_test_discount_curve("EUR-OIS", base_date))
        .expect("insert market curve")
        .insert(create_test_forward_curve("EUR-ESTR", base_date))
        .expect("insert market curve")
        .insert(create_test_hazard_curve("CORP-B", base_date))
        .expect("insert market curve");

    let flags = MarketRestoreFlags::RATES | MarketRestoreFlags::HAZARD | MarketRestoreFlags::FX;
    let combined_snapshot = MarketSnapshot::extract(&market_t0, flags);
    let combined = MarketSnapshot::restore_market(&market_t1, &combined_snapshot, flags)
        .expect("restore_market should succeed");

    let rates_snapshot = MarketSnapshot::extract(&market_t0, MarketRestoreFlags::RATES);
    let credit_snapshot = MarketSnapshot::extract(&market_t0, MarketRestoreFlags::HAZARD);
    let fx_snapshot = MarketSnapshot::extract(&market_t0, MarketRestoreFlags::FX);
    let stacked_rates =
        MarketSnapshot::restore_market(&market_t1, &rates_snapshot, MarketRestoreFlags::RATES)
            .expect("restore_market should succeed");
    let stacked_credit = MarketSnapshot::restore_market(
        &stacked_rates,
        &credit_snapshot,
        MarketRestoreFlags::HAZARD,
    )
    .expect("restore_market should succeed");
    let stacked =
        MarketSnapshot::restore_market(&stacked_credit, &fx_snapshot, MarketRestoreFlags::FX)
            .expect("restore_market should succeed");

    assert_eq!(
        combined
            .get_discount("USD-OIS")
            .expect("combined discount")
            .df(1.0),
        stacked
            .get_discount("USD-OIS")
            .expect("stacked discount")
            .df(1.0)
    );
    assert_eq!(
        combined
            .get_forward("USD-SOFR")
            .expect("combined forward")
            .df(1.0),
        stacked
            .get_forward("USD-SOFR")
            .expect("stacked forward")
            .df(1.0)
    );
    assert_eq!(
        combined
            .get_hazard("CORP-A")
            .expect("combined hazard")
            .hazard_rate(1.0),
        stacked
            .get_hazard("CORP-A")
            .expect("stacked hazard")
            .hazard_rate(1.0)
    );
    assert!(combined.fx().is_some());
    assert!(stacked.fx().is_some());
}

#[test]
fn test_restore_fx_with_none_snapshot_clears_current_fx() {
    let market_with_fx = MarketContext::new().insert_fx(sample_fx_matrix());
    let snapshot_without_fx = MarketSnapshot::default();

    let restored = MarketSnapshot::restore_market(
        &market_with_fx,
        &snapshot_without_fx,
        MarketRestoreFlags::FX,
    )
    .expect("restore_market should succeed");

    assert!(restored.fx().is_none());
}

#[test]
fn test_volatility_snapshot_extract() {
    let market = MarketContext::new();
    let snapshot = MarketSnapshot::extract(&market, MarketRestoreFlags::VOL);
    assert!(snapshot.surfaces.is_empty());
}

#[test]
fn test_scalars_snapshot_extract() {
    let market = MarketContext::new();
    let snapshot = MarketSnapshot::extract(&market, MarketRestoreFlags::SCALARS);
    assert_eq!(snapshot.prices.len(), 0);
    assert_eq!(snapshot.series.len(), 0);
    assert_eq!(snapshot.inflation_indices.len(), 0);
    assert_eq!(snapshot.dividends.len(), 0);
}

/// Quant review B2: `restore_market` must preserve every market-data family
/// the snapshot does not model. The previous implementation rebuilt the
/// context from scratch and silently dropped price / vol-index curves, SABR
/// vol cubes, collateral CSA mappings, etc., hard-failing (or silently
/// corrupting) every factor reprice for instruments that depend on them.
#[test]
fn test_restore_preserves_families_outside_the_snapshot_model() {
    use finstack_quant_core::market_data::surfaces::SabrParameterData;
    use finstack_quant_core::market_data::surfaces::VolCube;
    use finstack_quant_core::market_data::term_structures::{PriceCurve, PriceCurveKind};

    let as_of = date!(2025 - 01 - 15);
    let price_curve = PriceCurve::builder("WTI")
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .base_date(as_of)
        .knots([(0.0, 70.0), (1.0, 72.0)])
        .build()
        .unwrap();
    let vol_index = PriceCurve::builder("VIX")
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .kind(PriceCurveKind::VolIndex)
        .base_date(as_of)
        .knots([(0.0, 15.0), (1.0, 18.0)])
        .build()
        .unwrap();
    let sabr = SabrParameterData::new(0.035, 0.5, 0.4, -0.2, None).unwrap();
    let cube = VolCube::from_grid("USD-SWAPTION", &[1.0], &[5.0], &[sabr], &[0.03]).unwrap();

    let market_t1 = MarketContext::new()
        .insert(create_test_discount_curve("USD-OIS", as_of))
        .expect("insert market curve")
        .insert(create_test_hazard_curve("ACME-HAZ", as_of))
        .expect("insert market curve")
        .insert(price_curve)
        .expect("insert market curve")
        .insert(vol_index)
        .expect("insert market curve")
        .insert_vol_cube(cube);

    let market_t0 = MarketContext::new()
        .insert(create_test_discount_curve("USD-OIS", as_of))
        .expect("insert market curve");

    // Restore the rates family to T0: everything else must survive.
    let snapshot = MarketSnapshot::extract(&market_t0, MarketRestoreFlags::RATES);
    let restored = MarketSnapshot::restore_market(&market_t1, &snapshot, MarketRestoreFlags::RATES)
        .expect("restore_market should succeed");

    assert!(restored.get_discount("USD-OIS").is_ok(), "rates restored");
    assert!(restored.get_hazard("ACME-HAZ").is_ok(), "hazard preserved");
    assert!(
        restored.get_price_curve("WTI").is_ok(),
        "price curve must survive a rates restore"
    );
    assert!(
        restored.get_vol_index_curve("VIX").is_ok(),
        "vol-index curve must survive a rates restore"
    );
    assert!(
        restored.get_vol_cube("USD-SWAPTION").is_ok(),
        "SABR vol cube must survive a rates restore"
    );

    // A VOL-flagged restore replaces cubes wholesale: T0 has none, so the
    // cube must be gone afterwards (vol cubes belong to the VOL family now).
    let vol_snapshot = MarketSnapshot::extract(&market_t0, MarketRestoreFlags::VOL);
    let vol_restored =
        MarketSnapshot::restore_market(&market_t1, &vol_snapshot, MarketRestoreFlags::VOL)
            .expect("restore_market should succeed");
    assert!(
        vol_restored.get_vol_cube("USD-SWAPTION").is_err(),
        "VOL restore must replace vol cubes from the snapshot"
    );
    assert!(
        vol_restored.get_price_curve("WTI").is_ok(),
        "price curve must survive a vol restore"
    );
}
