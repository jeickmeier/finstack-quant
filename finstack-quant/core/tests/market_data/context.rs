//! Tests for the surrounding crate component and its documented behavior.
//!
use super::test_helpers::{
    sample_base_correlation_curve, sample_base_date, sample_discount_curve, sample_forward_curve,
    sample_hazard_curve, sample_inflation_curve, sample_vol_surface,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::bumps::{
    BumpMode, BumpSpec, BumpType, BumpUnits, MarketBump,
};
use finstack_quant_core::market_data::context::{CurveStorage, MarketContext};
use finstack_quant_core::market_data::dividends::{DividendEvent, DividendSchedule};
use finstack_quant_core::market_data::scalars::{
    InflationIndex, InflationObservation, MarketScalar, ScalarTimeSeries, SeriesExtrapolation,
    SeriesInterpolation,
};
use finstack_quant_core::market_data::surfaces::{
    FxDeltaVolSurface, SabrParameterData, VolCube, VolSurface,
};
use finstack_quant_core::market_data::term_structures::CreditIndexData;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{CurrencyPair, FxConversionPolicy, FxMatrix};
use finstack_quant_core::types::CurveId;
use std::sync::Arc;
use time::Month;

fn surface_node(surface: &VolSurface, expiry: f64, strike: f64) -> f64 {
    let row = surface
        .expiries()
        .iter()
        .position(|value| value.to_bits() == expiry.to_bits())
        .expect("expiry node");
    let column = surface
        .secondary_values()
        .iter()
        .position(|value| value.to_bits() == strike.to_bits())
        .expect("strike node");
    surface.vols()[row * surface.secondary_values().len() + column]
}

#[test]
fn vol_cube_accessors_reject_each_out_of_bounds_axis_before_flattening() {
    let params = SabrParameterData::new(0.03, 0.5, 0.3, -0.2, None).expect("SABR node");
    let cube = VolCube::from_grid(
        "CUBE",
        &[1.0, 2.0],
        &[1.0, 2.0],
        &[params; 4],
        &[0.01, 0.02, 0.03, 0.04],
    )
    .expect("cube");
    assert!((cube.forward_at(1, 0).expect("node (1, 0)") - 0.03).abs() < 1e-12);
    for (expiry, tenor) in [(0, 2), (2, 0), (usize::MAX, usize::MAX)] {
        assert!(cube.forward_at(expiry, tenor).is_err());
        assert!(cube.params_at(expiry, tenor).is_err());
    }
}

#[test]
fn volatility_objects_reject_blank_ids_before_context_insertion() {
    let mut wire = serde_json::to_value(sample_vol_surface()).expect("surface state");
    wire["id"] = serde_json::Value::String(" ".to_owned());
    assert!(serde_json::from_value::<VolSurface>(wire).is_err());

    let node = SabrParameterData::new(0.03, 0.5, 0.3, -0.2, None).expect("SABR node");
    assert!(VolCube::from_grid(" ", &[1.0], &[1.0], &[node], &[0.01]).is_err());
}

#[test]
fn condition_rejects_dates_before_source_base_date() {
    let context = MarketContext::new()
        .insert(sample_discount_curve("USD-OIS"))
        .expect("insert market curve");
    for date in [Date::MIN, sample_base_date() - time::Duration::days(1)] {
        assert!(context.condition(date).is_err());
    }
}

/// Quote-backed USD/EUR matrix: shocks need a provider whose state can be
/// captured and frozen (record CORE-CONVENTIONS-013 #11).
fn sample_fx_matrix() -> FxMatrix {
    let provider = finstack_quant_core::money::fx::SimpleFxProvider::new();
    provider
        .set_quotes(&[(Currency::USD, Currency::EUR, 0.9)])
        .expect("valid quote");
    FxMatrix::new(Arc::new(provider), None)
}

#[test]
fn curve_storage_helpers() {
    let discount = CurveStorage::Discount(Arc::new(sample_discount_curve("USD-OIS")));
    assert_eq!(discount.curve_type(), "Discount");

    let forward = CurveStorage::Forward(Arc::new(sample_forward_curve("USD-LIBOR")));
    assert_eq!(forward.curve_type(), "Forward");

    let hazard = CurveStorage::Hazard(Arc::new(sample_hazard_curve("CDX")));
    assert_eq!(hazard.curve_type(), "Hazard");

    let inflation = CurveStorage::Inflation(Arc::new(sample_inflation_curve("USD-CPI")));
    assert_eq!(inflation.curve_type(), "Inflation");

    let base_corr = CurveStorage::BaseCorrelation(Arc::new(sample_base_correlation_curve("CDX")));
    assert_eq!(base_corr.curve_type(), "BaseCorrelation");
}

#[test]
fn market_context_inserts_and_retrieves_curves() {
    let ctx = MarketContext::new()
        .insert(sample_discount_curve("USD-OIS"))
        .expect("insert market curve")
        .insert(sample_forward_curve("USD-LIBOR"))
        .expect("insert market curve")
        .insert(sample_hazard_curve("CDX"))
        .expect("insert market curve")
        .insert(sample_inflation_curve("USD-CPI"))
        .expect("insert market curve")
        .insert(sample_base_correlation_curve("CDX-BC"))
        .expect("insert market curve");

    let stats = ctx.stats();
    assert_eq!(stats.total_curves, 5);

    assert_eq!(
        ctx.get_discount("USD-OIS").unwrap().id().as_str(),
        "USD-OIS"
    );
    assert_eq!(
        ctx.get_forward("USD-LIBOR").unwrap().id().as_str(),
        "USD-LIBOR"
    );
    assert_eq!(ctx.get_hazard("CDX").unwrap().id().as_str(), "CDX");
    assert_eq!(
        ctx.get_inflation_curve("USD-CPI").unwrap().id().as_str(),
        "USD-CPI"
    );
    assert_eq!(
        ctx.get_base_correlation("CDX-BC").unwrap().id().as_str(),
        "CDX-BC"
    );
}

#[test]
fn market_context_getters_accept_preparsed_curve_ids() {
    let ctx = MarketContext::new()
        .insert(sample_discount_curve("USD-OIS"))
        .expect("insert market curve")
        .insert(sample_forward_curve("USD-LIBOR"))
        .expect("insert market curve")
        .insert(sample_hazard_curve("CDX"))
        .expect("insert market curve");

    assert_eq!(
        ctx.get_discount(CurveId::from("USD-OIS").as_str())
            .unwrap()
            .id()
            .as_str(),
        "USD-OIS"
    );
    assert_eq!(
        ctx.get_forward(CurveId::from("USD-LIBOR").as_str())
            .unwrap()
            .id()
            .as_str(),
        "USD-LIBOR"
    );
    assert_eq!(
        ctx.get_hazard(CurveId::from("CDX").as_str())
            .unwrap()
            .id()
            .as_str(),
        "CDX"
    );
}

#[test]
fn market_context_typed_mut_variants_store_curves() {
    let discount = sample_discount_curve("USD-OIS");
    let forward = sample_forward_curve("USD-LIBOR");

    let ctx = MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert(forward)
        .expect("insert market curve");

    assert_eq!(
        ctx.get_discount("USD-OIS").unwrap().id().as_str(),
        "USD-OIS"
    );
    assert_eq!(
        ctx.get_forward("USD-LIBOR").unwrap().id().as_str(),
        "USD-LIBOR"
    );
}

#[test]
fn market_context_manages_fx_and_scalars() {
    let vol_surface = sample_vol_surface();
    let series = ScalarTimeSeries::new(
        "CPI",
        vec![
            (sample_base_date(), 100.0),
            (
                Date::from_calendar_date(2024, Month::February, 1).unwrap(),
                101.0,
            ),
        ],
        Some(Currency::USD),
        SeriesInterpolation::Linear,
        SeriesExtrapolation::Error,
    )
    .unwrap();

    let index = InflationIndex::new(
        "US-CPI",
        vec![
            InflationObservation {
                reference_month: Date::from_calendar_date(2024, Month::January, 1).unwrap(),
                value: 100.0,
                available_on: Date::from_calendar_date(2024, Month::February, 13).unwrap(),
            },
            InflationObservation {
                reference_month: Date::from_calendar_date(2024, Month::February, 1).unwrap(),
                value: 101.0,
                available_on: Date::from_calendar_date(2024, Month::March, 12).unwrap(),
            },
        ],
        Currency::USD,
        Date::from_calendar_date(2024, Month::April, 1).unwrap(),
    )
    .unwrap();

    let dividends = DividendSchedule::new(
        "AAPL-DIVS",
        "AAPL",
        "AAPL",
        Currency::USD,
        vec![
            DividendEvent::new(
                "distribution-1",
                sample_base_date(),
                sample_base_date(),
                Money::new(1.0, Currency::USD).expect("valid money fixture"),
            )
            .unwrap(),
        ],
    )
    .expect("valid dividend schedule");
    let credit_index = CreditIndexData::builder()
        .num_constituents(1)
        .recovery_rate(0.4)
        .index_credit_curve(Arc::new(sample_hazard_curve("CDX")))
        .base_correlation_curve(Arc::new(sample_base_correlation_curve("CDX-BC")))
        .build()
        .unwrap();

    let ctx = MarketContext::new()
        .insert_fx(sample_fx_matrix())
        .insert(sample_discount_curve("USD-OIS"))
        .expect("insert market curve")
        .insert_series(series)
        .insert_inflation_index(index)
        .insert_dividends(dividends)
        .insert(Arc::clone(credit_index.index_credit_curve()))
        .expect("insert market curve")
        .insert(Arc::clone(credit_index.base_correlation_curve()))
        .expect("insert market curve")
        .insert_credit_index("CDX", credit_index)
        .expect("canonical credit index")
        .insert_surface(vol_surface.clone())
        .insert_price("USD-PRIME", MarketScalar::unitless(0.05).unwrap());

    assert!(ctx.get_surface(vol_surface.id()).is_ok());
    let v = ctx
        .get_price("USD-PRIME")
        .unwrap()
        .get_unitless()
        .expect("unexpected scalar variant");
    assert!((v - 0.05).abs() < 1e-12);

    assert_eq!(
        ctx.get_series("CPI").unwrap().currency(),
        Some(Currency::USD)
    );
    assert!(ctx.get_inflation_index("US-CPI").is_ok());
    assert!(
        ctx.dividends_iter()
            .any(|(id, _)| id.as_str() == "AAPL-DIVS")
    );
    assert!(ctx.get_credit_index("CDX").is_ok());

    let ids: Vec<_> = ctx
        .curve_ids()
        .iter()
        .map(|c| c.as_str().to_string())
        .collect();
    assert!(ids.contains(&"USD-OIS".to_string()));
}

#[test]
fn market_context_supports_curve_bumps() {
    let ctx = MarketContext::new()
        .insert(sample_discount_curve("USD-OIS"))
        .expect("insert market curve")
        .insert(sample_forward_curve("USD-LIBOR"))
        .expect("insert market curve");

    // Get the original discount factor for verification
    let orig_disc = ctx.get_discount("USD-OIS").unwrap();
    let orig_df_5y = orig_disc.df(5.0).unwrap();

    let bumped = ctx
        .bump([MarketBump::DiscountCurve {
            id: CurveId::new("USD-OIS"),
            spec: BumpSpec::parallel_bp(50.0),
        }])
        .expect("bump should succeed");

    // Original context is unchanged
    let orig_disc_after = ctx.get_discount("USD-OIS").unwrap();
    assert_eq!(
        orig_disc_after.df(5.0).unwrap(),
        orig_df_5y,
        "original context unchanged"
    );

    // Bumped context has the curve under the same ID, but with bumped values
    let bumped_disc = bumped.get_discount("USD-OIS").unwrap();
    assert_ne!(
        bumped_disc.df(5.0).unwrap(),
        orig_df_5y,
        "bumped curve has different values"
    );
    assert!(
        bumped_disc.df(5.0).unwrap() < orig_df_5y,
        "bumped curve has lower discount factors (higher rates)"
    );
}

#[test]
fn market_context_bumps_surfaces_and_scalars() {
    let surface = sample_vol_surface();
    let price = MarketScalar::price(Money::new(100.0, Currency::USD).expect("valid money fixture"));
    let series = ScalarTimeSeries::new(
        "TS",
        vec![
            (sample_base_date(), 10.0),
            (sample_base_date() + time::Duration::days(30), 12.0),
        ],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .unwrap();

    let ctx = MarketContext::new()
        .insert_surface(surface.clone())
        .insert_price("EQ-SPOT", price)
        .insert_series(series);

    let original_vol = surface_node(&surface, 0.5, 1.0);
    let original_price = ctx
        .get_price("EQ-SPOT")
        .unwrap()
        .get_price()
        .expect("unexpected scalar variant")
        .amount();
    let original_series = ctx
        .get_series("TS")
        .unwrap()
        .get_value(sample_base_date())
        .unwrap();

    let bumped = ctx
        .bump([
            MarketBump::VolSurface {
                id: CurveId::from("EQ-VOL"),
                spec: BumpSpec::multiplier(1.10),
            },
            MarketBump::PriceScalar {
                id: CurveId::from("EQ-SPOT"),
                spec: BumpSpec {
                    mode: BumpMode::Multiplicative,
                    units: BumpUnits::Factor,
                    value: 1.05,
                    bump_type: BumpType::Parallel,
                },
            },
            MarketBump::Series {
                id: CurveId::from("TS"),
                spec: BumpSpec {
                    mode: BumpMode::Additive,
                    units: BumpUnits::Fraction,
                    value: 0.10,
                    bump_type: BumpType::Parallel,
                },
            },
        ])
        .expect("bump should succeed");

    let bumped_surface = bumped.get_surface("EQ-VOL").unwrap();
    let bumped_vol = surface_node(&bumped_surface, 0.5, 1.0);
    assert!(bumped_vol > original_vol);

    let bumped_price = bumped
        .get_price("EQ-SPOT")
        .unwrap()
        .get_price()
        .expect("unexpected scalar variant")
        .amount();
    assert!((bumped_price - original_price * 1.05).abs() < 1e-9);

    let bumped_series_value = bumped
        .get_series("TS")
        .unwrap()
        .get_value(sample_base_date())
        .unwrap();
    assert!((bumped_series_value - (original_series + 0.10)).abs() < 1e-9);
}

#[test]
fn market_context_roll_forward_keeps_credit_index_curves_consistent() {
    let hazard = sample_hazard_curve("CDX");
    let base_corr = sample_base_correlation_curve("CDX-BC");
    let credit_index = CreditIndexData::builder()
        .num_constituents(125)
        .recovery_rate(0.4)
        .index_credit_curve(Arc::new(hazard.clone()))
        .base_correlation_curve(Arc::new(base_corr.clone()))
        .build()
        .unwrap();

    let rolled = MarketContext::new()
        .insert(hazard)
        .expect("insert market curve")
        .insert(base_corr)
        .expect("insert market curve")
        .insert_credit_index("CDX-IG", credit_index)
        .expect("canonical credit index")
        .condition(sample_base_date() + time::Duration::days(30))
        .unwrap();

    let direct_hazard = rolled.get_hazard("CDX").unwrap();
    let bundled_credit_index = rolled.get_credit_index("CDX-IG").unwrap();

    assert_eq!(
        bundled_credit_index.index_credit_curve().base_date(),
        direct_hazard.base_date(),
        "credit index bundle should stay aligned with rolled hazard curve"
    );
}
#[test]
fn generic_curve_replace_rebinds_credit_index_dependencies() {
    let original_hazard = sample_hazard_curve("CDX");
    let base_corr = sample_base_correlation_curve("CDX-BC");
    let credit_index = CreditIndexData::builder()
        .num_constituents(125)
        .recovery_rate(0.4)
        .index_credit_curve(Arc::new(original_hazard.clone()))
        .base_correlation_curve(Arc::new(base_corr.clone()))
        .build()
        .unwrap();

    let replacement_hazard =
        finstack_quant_core::market_data::term_structures::HazardCurve::builder("CDX")
            .base_date(sample_base_date() + time::Duration::days(30))
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([(1.0, 0.02), (3.0, 0.025), (5.0, 0.03)])
            .recovery_rate(0.40)
            .build()
            .unwrap();

    let ctx = MarketContext::new()
        .insert(original_hazard)
        .expect("insert market curve")
        .insert(base_corr)
        .expect("insert market curve")
        .insert_credit_index("CDX-IG", credit_index)
        .expect("canonical credit index")
        .insert(replacement_hazard)
        .expect("insert market curve");

    let direct_hazard = ctx.get_hazard("CDX").unwrap();
    let bundled_credit_index = ctx.get_credit_index("CDX-IG").unwrap();
    assert_eq!(
        bundled_credit_index.index_credit_curve().base_date(),
        direct_hazard.base_date()
    );
}

#[test]
fn generic_cross_type_curve_replacement_is_rejected_and_preserves_credit_index() {
    let hazard = sample_hazard_curve("CDX");
    let correlation = sample_base_correlation_curve("CDX-BC");
    let index = CreditIndexData::builder()
        .num_constituents(125)
        .recovery_rate(0.4)
        .index_credit_curve(Arc::new(hazard.clone()))
        .base_correlation_curve(Arc::new(correlation.clone()))
        .build()
        .expect("valid index");
    let market = MarketContext::new()
        .insert(hazard)
        .expect("insert market curve")
        .insert(correlation)
        .expect("insert market curve")
        .insert_credit_index("CDX-IG", index)
        .expect("valid canonical index");
    assert!(market.clone().insert(sample_discount_curve("CDX")).is_err());
    assert!(market.get_hazard("CDX").is_ok());
    assert!(market.get_discount("CDX").is_err());
    assert!(market.get_credit_index("CDX-IG").is_ok());
}

#[test]
fn credit_index_insert_uses_canonical_dependencies_before_roundtrip_or_other_inserts() {
    use finstack_quant_core::market_data::term_structures::{BaseCorrelationCurve, HazardCurve};
    use std::collections::BTreeMap;

    let hazard = |id: &str, rate| {
        Arc::new(
            HazardCurve::builder(id)
                .base_date(sample_base_date())
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .recovery_rate(0.4)
                .knots([(1.0, rate), (5.0, rate)])
                .build()
                .expect("hazard"),
        )
    };
    let canonical_hazard = hazard("INDEX-HAZ", 0.02);
    let canonical_issuer = hazard("ISSUER-HAZ", 0.03);
    let canonical_correlation = Arc::new(sample_base_correlation_curve("CORR"));
    let stale_correlation = Arc::new(
        BaseCorrelationCurve::builder("CORR")
            .knots([(3.0, 0.1), (100.0, 0.15)])
            .build()
            .expect("stale correlation"),
    );
    let index = CreditIndexData::builder()
        .num_constituents(1)
        .recovery_rate(0.4)
        .index_credit_curve(hazard("INDEX-HAZ", 0.1))
        .base_correlation_curve(stale_correlation)
        .issuer_curves(BTreeMap::from([(
            "ISSUER".to_owned(),
            hazard("ISSUER-HAZ", 0.2),
        )]))
        .build()
        .expect("index");
    let context = MarketContext::new()
        .insert(Arc::clone(&canonical_hazard))
        .expect("insert market curve")
        .insert(Arc::clone(&canonical_issuer))
        .expect("insert market curve")
        .insert(Arc::clone(&canonical_correlation))
        .expect("insert market curve")
        .insert_credit_index("INDEX", index)
        .expect("all dependencies present");
    let index = context.get_credit_index("INDEX").expect("index");
    assert!(Arc::ptr_eq(index.index_credit_curve(), &canonical_hazard));
    assert!(Arc::ptr_eq(
        index.base_correlation_curve(),
        &canonical_correlation
    ));
    assert!(Arc::ptr_eq(
        &index.issuer_credit_curves().expect("issuer curves")["ISSUER"],
        &canonical_issuer,
    ));

    let restored: MarketContext =
        serde_json::from_str(&serde_json::to_string(&context).expect("serialize canonical market"))
            .expect("restore canonical market");
    let unrelated = context
        .clone()
        .insert(sample_discount_curve("UNRELATED"))
        .expect("insert market curve");
    for market in [&context, &restored, &unrelated] {
        let index = market.get_credit_index("INDEX").expect("index");
        assert!((index.index_credit_curve().sp(5.0).expect("sp") - (-0.1_f64).exp()).abs() < 1e-14);
        assert!(Arc::ptr_eq(
            index.index_credit_curve(),
            &market.get_hazard("INDEX-HAZ").expect("canonical hazard"),
        ));
        assert!(Arc::ptr_eq(
            index.base_correlation_curve(),
            &market
                .get_base_correlation("CORR")
                .expect("canonical correlation"),
        ));
    }
}

#[test]
fn credit_index_insert_rejects_missing_or_wrong_type_dependencies_atomically() {
    use std::collections::BTreeMap;

    let hazard = Arc::new(sample_hazard_curve("CDX"));
    let correlation = Arc::new(sample_base_correlation_curve("CDX-BC"));
    let index = CreditIndexData::builder()
        .num_constituents(1)
        .recovery_rate(0.4)
        .index_credit_curve(Arc::clone(&hazard))
        .base_correlation_curve(Arc::clone(&correlation))
        .build()
        .expect("index");
    for mut context in [
        MarketContext::new(),
        MarketContext::new()
            .insert(Arc::clone(&hazard))
            .expect("insert market curve"),
        MarketContext::new()
            .insert(sample_discount_curve("CDX"))
            .expect("insert market curve")
            .insert(Arc::clone(&correlation))
            .expect("insert market curve"),
    ] {
        let before = serde_json::to_string(&context).expect("before");
        assert!(
            context
                .insert_credit_index_mut("INDEX", index.clone())
                .is_err()
        );
        assert_eq!(serde_json::to_string(&context).expect("after"), before);
    }

    let mut context = MarketContext::new()
        .insert(hazard)
        .expect("insert market curve")
        .insert(correlation)
        .expect("insert market curve")
        .insert_credit_index("INDEX", index.clone())
        .expect("index dependencies");
    let original = context.get_credit_index("INDEX").expect("original index");
    let missing_issuer = index
        .to_builder()
        .issuer_curves(BTreeMap::from([(
            "ISSUER".to_owned(),
            Arc::new(sample_hazard_curve("MISSING-ISSUER")),
        )]))
        .build()
        .expect("valid index with issuer curve");
    assert!(
        context
            .insert_credit_index_mut("INDEX", missing_issuer)
            .is_err()
    );
    assert!(Arc::ptr_eq(
        &context.get_credit_index("INDEX").expect("unchanged index"),
        &original
    ));
}

#[test]
fn credit_index_to_builder_revalidates_modified_fields() {
    use std::collections::BTreeMap;

    let hazard = Arc::new(sample_hazard_curve("HAZ"));
    let correlation = Arc::new(sample_base_correlation_curve("CORR"));
    let index = CreditIndexData::builder()
        .num_constituents(2)
        .recovery_rate(0.4)
        .index_credit_curve(Arc::clone(&hazard))
        .base_correlation_curve(Arc::clone(&correlation))
        .issuer_curves(BTreeMap::from([
            ("A".to_owned(), Arc::clone(&hazard)),
            ("B".to_owned(), Arc::clone(&hazard)),
        ]))
        .issuer_weights(BTreeMap::from([
            ("A".to_owned(), 0.5),
            ("B".to_owned(), 0.5),
        ]))
        .build()
        .expect("valid aggregate");
    assert!(index.to_builder().num_constituents(0).build().is_err());
    assert!(index.to_builder().num_constituents(3).build().is_err());
    assert!(index.to_builder().recovery_rate(f64::NAN).build().is_err());
    assert!(index.to_builder().recovery_rate(-0.1).build().is_err());
    assert!(
        index
            .to_builder()
            .issuer_curves(BTreeMap::from([("A".to_owned(), Arc::clone(&hazard))]))
            .build()
            .is_err()
    );
    assert!(
        index
            .to_builder()
            .issuer_weights(BTreeMap::from([("A".to_owned(), 1.0)]))
            .build()
            .is_err()
    );
    assert!(
        index
            .to_builder()
            .issuer_recovery_rates(BTreeMap::from([("UNKNOWN".to_owned(), 0.4)]))
            .build()
            .is_err()
    );
}

#[test]
fn retaining_curves_removes_dangling_indices() {
    use std::collections::BTreeMap;

    let hazard = Arc::new(sample_hazard_curve("INDEX-HAZ"));
    let issuer = Arc::new(sample_hazard_curve("ISSUER-HAZ"));
    let correlation = Arc::new(sample_base_correlation_curve("CORR"));
    let index = CreditIndexData::builder()
        .num_constituents(1)
        .recovery_rate(0.4)
        .index_credit_curve(Arc::clone(&hazard))
        .base_correlation_curve(Arc::clone(&correlation))
        .issuer_curves(BTreeMap::from([("ISSUER".to_owned(), Arc::clone(&issuer))]))
        .build()
        .expect("index");
    let curves_only = MarketContext::new()
        .insert(hazard)
        .expect("insert market curve")
        .insert(issuer)
        .expect("insert market curve")
        .insert(correlation)
        .expect("insert market curve")
        .insert(sample_discount_curve("USD-OIS"))
        .expect("insert market curve");
    let context = curves_only
        .clone()
        .insert_credit_index("INDEX", index)
        .expect("index dependencies");

    for removed in ["INDEX-HAZ", "ISSUER-HAZ", "CORR"] {
        let mut retained = context.clone();
        assert!(
            retained
                .retain_curves_mut(|id, _| id.as_str() != removed)
                .is_err(),
            "removing credit index dependency {removed} must fail atomically"
        );
        assert!(retained.get_credit_index("INDEX").is_ok());
        assert!(retained.curve(removed).is_some());

        let mut retained = curves_only.clone();
        retained
            .retain_curves_mut(|id, _| id.as_str() != removed)
            .expect("retaining after removing dependent credit index succeeds");
        assert!(retained.curve(removed).is_none());
        let json = serde_json::to_string(&retained).expect("snapshot after retention");
        let _: MarketContext = serde_json::from_str(&json).expect("no dangling references");
    }

    let mut linked = context.clone();
    linked
        .insert_discount_with_projection(
            linked.get_discount("USD-OIS").unwrap(),
            Some(
                finstack_quant_core::market_data::term_structures::OvernightProjection {
                    projection_curve_id: "SOFR-PROJ".into(),
                    index_id: "SOFR".into(),
                },
            ),
        )
        .unwrap();
    let before = serde_json::to_value(&linked).unwrap();
    assert!(
        linked
            .retain_curves_mut(|id, _| !matches!(
                id.as_str(),
                "USD-OIS" | "SOFR-PROJ" | "INDEX-HAZ"
            ))
            .is_err()
    );
    assert_eq!(serde_json::to_value(&linked).unwrap(), before);

    let mut retained = context;
    retained
        .retain_curves_mut(|id, _| id.as_str() != "USD-OIS")
        .expect("removing unrelated curve succeeds");
    assert!(retained.get_credit_index("INDEX").is_ok());
    let json = serde_json::to_string(&retained).expect("snapshot without discount curve");
    let _: MarketContext = serde_json::from_str(&json).expect("snapshot restores");
}

#[test]
fn cross_type_curve_replacement_rejects_atomically_and_preserves_credit_index() {
    let original_hazard = sample_hazard_curve("CDX");
    let replacement_discount = sample_discount_curve("CDX");
    let base_corr = sample_base_correlation_curve("CDX-BC");
    let credit_index = CreditIndexData::builder()
        .num_constituents(125)
        .recovery_rate(0.4)
        .index_credit_curve(Arc::new(original_hazard.clone()))
        .base_correlation_curve(Arc::new(base_corr.clone()))
        .build()
        .unwrap();

    let mut ctx = MarketContext::new()
        .insert(original_hazard)
        .expect("insert market curve")
        .insert(base_corr)
        .expect("insert market curve")
        .insert_credit_index("CDX-IG", credit_index)
        .expect("canonical credit index");

    assert!(ctx.insert_mut(replacement_discount.clone()).is_err());
    assert!(ctx.get_hazard("CDX").is_ok());
    assert!(ctx.get_discount("CDX").is_err());
    assert!(ctx.get_credit_index("CDX-IG").is_ok());

    let err = ctx
        .insert(replacement_discount)
        .expect_err("cross-family replacement must fail");
    assert!(err.to_string().contains("CDX"));
}

#[test]
fn insert_inflation_index_uses_embedded_id_and_replaces_existing_index() {
    let index = InflationIndex::new(
        "US-CPI",
        vec![
            InflationObservation {
                reference_month: Date::from_calendar_date(2024, Month::January, 1).unwrap(),
                value: 100.0,
                available_on: Date::from_calendar_date(2024, Month::February, 13).unwrap(),
            },
            InflationObservation {
                reference_month: Date::from_calendar_date(2024, Month::February, 1).unwrap(),
                value: 101.0,
                available_on: Date::from_calendar_date(2024, Month::March, 12).unwrap(),
            },
        ],
        Currency::USD,
        Date::from_calendar_date(2024, Month::April, 1).unwrap(),
    )
    .unwrap();

    let original = Arc::new(index);
    let mut market = MarketContext::new().insert_inflation_index(Arc::clone(&original));
    assert!(Arc::ptr_eq(
        &market.get_inflation_index("US-CPI").unwrap(),
        &original
    ));

    let replacement = Arc::new(original.as_ref().clone());
    market.insert_inflation_index_mut(Arc::clone(&replacement));
    assert!(Arc::ptr_eq(
        &market.get_inflation_index("US-CPI").unwrap(),
        &replacement
    ));
    assert_eq!(market.inflation_indices_iter().count(), 1);
}

#[test]
fn inflation_key_rate_bump_preserves_curve_metadata() {
    let curve =
        finstack_quant_core::market_data::term_structures::InflationCurve::builder("US-CPI")
            .base_date(sample_base_date())
            .day_count(finstack_quant_core::dates::DayCount::Act360)
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
            .knots([(0.0, 100.0), (1.0, 102.0), (2.0, 104.0)])
            .build()
            .unwrap();

    let bumped = MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .bump([MarketBump::InflationCurve {
            id: CurveId::from("US-CPI"),
            spec: BumpSpec::triangular_key_rate_bucket_bp(Some(0.0), 1.0, Some(2.0), 25.0),
        }])
        .unwrap();

    let bumped_curve = bumped.get_inflation_curve("US-CPI").unwrap();
    assert_eq!(bumped_curve.base_date(), sample_base_date());
    assert_eq!(
        bumped_curve.day_count(),
        finstack_quant_core::dates::DayCount::Act360
    );
    assert_eq!(
        bumped_curve.interp_style(),
        finstack_quant_core::math::interp::InterpStyle::Linear
    );
    assert_eq!(
        bumped_curve.extrapolation(),
        finstack_quant_core::math::interp::ExtrapolationPolicy::Flat
    );
}

#[test]
fn market_context_handles_additional_introspection() {
    let mut ctx = MarketContext::new();
    assert!(ctx.is_empty());

    ctx = ctx
        .insert(sample_discount_curve("USD-OIS"))
        .expect("insert market curve");
    assert!(!ctx.is_empty());
    assert!(ctx.curve("USD-OIS").is_some());

    assert_eq!(ctx.iter_discount_curves().count(), 1);

    let stats = ctx.stats();
    assert_eq!(stats.total_curves, 1);
    assert!(!stats.has_fx);
}

#[test]
fn market_context_update_and_bump_failures() {
    let base_corr = Arc::new(sample_base_correlation_curve("CDX-BC"));
    let hazard = Arc::new(sample_hazard_curve("CDX"));
    let credit_index = CreditIndexData::builder()
        .num_constituents(1)
        .recovery_rate(0.4)
        .index_credit_curve(Arc::clone(&hazard))
        .base_correlation_curve(Arc::clone(&base_corr))
        .build()
        .unwrap();

    let ctx = MarketContext::new()
        .insert(hazard.as_ref().clone())
        .expect("insert market curve")
        .insert(base_corr.as_ref().clone())
        .expect("insert market curve")
        .insert_credit_index("CDX", credit_index)
        .expect("canonical credit index");
    assert!(
        ctx.bump([MarketBump::DiscountCurve {
            id: CurveId::new("MISSING"),
            spec: BumpSpec::parallel_bp(10.0),
        }])
        .is_err()
    );
}

#[test]
fn market_context_mutations_preserve_and_report_credit_index_rebind_status() {
    let hazard = sample_hazard_curve("CDX");
    let base_corr = sample_base_correlation_curve("CDX-BC");
    let credit_index = CreditIndexData::builder()
        .num_constituents(125)
        .recovery_rate(0.4)
        .index_credit_curve(Arc::new(hazard.clone()))
        .base_correlation_curve(Arc::new(base_corr.clone()))
        .build()
        .unwrap();

    let ctx = MarketContext::new()
        .insert(hazard)
        .expect("insert market curve")
        .insert(base_corr)
        .expect("insert market curve")
        .insert_credit_index("CDX-IG", credit_index)
        .expect("canonical credit index");

    let bumped = ctx
        .bump([MarketBump::BaseCorrBucketPts {
            surface_id: CurveId::from("CDX-BC"),
            detachments: Some(vec![7.0]),
            points: 0.01,
        }])
        .expect("base-correlation bump should succeed");

    assert!(bumped.get_credit_index("CDX-IG").is_ok());

    let mut cross_type = bumped;
    assert!(
        cross_type
            .retain_curves_mut(|id, _| id.as_str() != "CDX")
            .is_err()
    );
    assert!(cross_type.get_credit_index("CDX-IG").is_ok());
    assert!(cross_type.get_hazard("CDX").is_ok());
}

#[test]
fn market_context_roll_forward_propagates_errors_and_metadata() {
    let stable = MarketContext::new()
        .insert(sample_discount_curve("USD-OIS"))
        .expect("insert market curve");
    let rolled = stable
        .condition(sample_base_date() + time::Duration::days(30))
        .expect("short condition should succeed");

    assert!(rolled.get_discount("USD-OIS").is_ok());

    let sparse =
        finstack_quant_core::market_data::term_structures::DiscountCurve::builder("SPARSE")
            .base_date(sample_base_date())
            .knots([(0.0, 1.0), (0.25, 0.99)])
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Error)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .build()
            .unwrap();
    MarketContext::new()
        .insert(sparse)
        .expect("insert market curve")
        .condition(sample_base_date() + time::Duration::days(400))
        .expect_err("conditioning past sparse curve support should fail");
}

#[test]
fn market_context_snapshot_restore_mutators_drop_and_replace_owned_families() {
    let series_keep = ScalarTimeSeries::new(
        "KEEP",
        vec![
            (sample_base_date(), 1.0),
            (sample_base_date() + time::Duration::days(30), 2.0),
        ],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .unwrap();
    let series_drop = ScalarTimeSeries::new(
        "DROP",
        vec![
            (sample_base_date(), 3.0),
            (sample_base_date() + time::Duration::days(30), 4.0),
        ],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .unwrap();
    let index = InflationIndex::new(
        "US-CPI",
        vec![
            InflationObservation {
                reference_month: sample_base_date(),
                value: 100.0,
                available_on: sample_base_date() + time::Duration::days(40),
            },
            InflationObservation {
                reference_month: sample_base_date() + time::Duration::days(31),
                value: 101.0,
                available_on: sample_base_date() + time::Duration::days(70),
            },
        ],
        Currency::USD,
        sample_base_date() + time::Duration::days(90),
    )
    .unwrap();
    let divs = DividendSchedule::new(
        "DIVS",
        "DIVS",
        "DIVS",
        Currency::USD,
        vec![
            DividendEvent::new(
                "distribution-1",
                sample_base_date(),
                sample_base_date(),
                Money::new(1.0, Currency::USD).expect("valid money fixture"),
            )
            .unwrap(),
        ],
    )
    .expect("valid dividend schedule");
    let cube = VolCube::from_grid(
        "SWPT",
        &[1.0],
        &[5.0],
        &[SabrParameterData::new(0.035, 0.5, 0.4, -0.2, None).unwrap()],
        &[0.03],
    )
    .unwrap();
    let fx_delta = FxDeltaVolSurface::from_params(
        finstack_quant_core::market_data::surfaces::FxDeltaVolSurfaceParams {
            id: "EURUSD-DELTA-VOL".into(),
            pair: CurrencyPair::new(Currency::EUR, Currency::USD).unwrap(),
            expiries: vec![0.25, 1.0],
            atm_vols: vec![0.08, 0.09],
            rr_25d: vec![0.01, 0.015],
            bf_25d: vec![0.005, 0.007],
            rr_10d: None,
            bf_10d: None,
            expiry_clock: None,
        },
    )
    .unwrap();

    let mut ctx = MarketContext::new()
        .insert(sample_discount_curve("USD-OIS"))
        .expect("insert market curve")
        .insert(sample_forward_curve("USD-LIBOR"))
        .expect("insert market curve")
        .insert_surface(sample_vol_surface())
        .insert_vol_cube(cube)
        .insert_price("SPOT", MarketScalar::unitless(100.0).unwrap())
        .insert_series(series_keep)
        .insert_series(series_drop)
        .insert_inflation_index(index)
        .insert_dividends(divs);
    ctx.insert_fx_delta_vol_surface_mut(fx_delta);

    ctx.retain_curves_mut(|id, _| id.as_str() == "USD-OIS")
        .unwrap();
    ctx.retain_series_mut(|id, _| id.as_str() == "KEEP")
        .replace_surfaces_mut([(
            CurveId::from("NEW-VOL"),
            Arc::new({
                use finstack_quant_core::market_data::surfaces::{
                    VolInterpolationMode, VolQuoteType, VolSurfaceAxis,
                };
                VolSurface::builder("NEW-VOL")
                    .expiries(&[0.5])
                    .secondary_values(&[1.0])
                    .secondary_axis(VolSurfaceAxis::Strike)
                    .quote_type(VolQuoteType::BlackLognormal)
                    .interpolation_mode(VolInterpolationMode::Vol)
                    .row(&[0.20])
                    .build()
                    .unwrap()
            }),
        )])
        .unwrap()
        .replace_vol_cubes_mut([(
            CurveId::from("NEW-SWPT"),
            Arc::new(
                VolCube::from_grid(
                    "NEW-SWPT",
                    &[1.0],
                    &[5.0],
                    &[SabrParameterData::new(0.030, 0.5, 0.3, -0.1, None).unwrap()],
                    &[0.025],
                )
                .unwrap(),
            ),
        )])
        .unwrap()
        .replace_fx_delta_vol_surfaces_mut([(
            CurveId::from("GBPUSD-DELTA-VOL"),
            Arc::new(
                FxDeltaVolSurface::from_params(
                    finstack_quant_core::market_data::surfaces::FxDeltaVolSurfaceParams {
                        id: "GBPUSD-DELTA-VOL".into(),
                        pair: CurrencyPair::new(Currency::GBP, Currency::USD).unwrap(),
                        expiries: vec![0.25, 1.0],
                        atm_vols: vec![0.07, 0.08],
                        rr_25d: vec![0.01, 0.012],
                        bf_25d: vec![0.004, 0.006],
                        rr_10d: None,
                        bf_10d: None,
                        expiry_clock: None,
                    },
                )
                .unwrap(),
            ),
        )])
        .unwrap();

    assert!(ctx.get_discount("USD-OIS").is_ok());
    assert!(ctx.get_forward("USD-LIBOR").is_err());
    assert!(ctx.get_series("KEEP").is_ok());
    assert!(ctx.get_series("DROP").is_err());
    assert!(ctx.get_surface("EQ-VOL").is_err());
    assert!(ctx.get_surface("NEW-VOL").is_ok());
    assert!(ctx.get_vol_cube("SWPT").is_err());
    assert!(ctx.get_vol_cube("NEW-SWPT").is_ok());
    assert!(ctx.get_fx_delta_vol_surface("EURUSD-DELTA-VOL").is_err());
    assert!(ctx.get_fx_delta_vol_surface("GBPUSD-DELTA-VOL").is_ok());

    ctx.clear_prices_mut()
        .retain_series_mut(|_, _| false)
        .clear_inflation_indices_mut()
        .clear_dividends_mut();
    assert!(ctx.get_price("SPOT").is_err());
    assert!(ctx.get_series("KEEP").is_err());
    assert!(ctx.get_inflation_index("US-CPI").is_err());
    assert!(ctx.dividends_iter().all(|(id, _)| id.as_str() != "DIVS"));
}

#[test]
fn market_context_getters_type_mismatch_and_not_found() {
    let ctx = MarketContext::new()
        .insert(sample_discount_curve("USD-OIS"))
        .expect("insert market curve")
        .insert(sample_forward_curve("USD-LIBOR"))
        .expect("insert market curve")
        .insert_surface(sample_vol_surface())
        .insert_price("EQ-SPOT", MarketScalar::unitless(1.0).unwrap());

    // Not found cases
    assert!(ctx.get_discount("MISSING").is_err());
    assert!(ctx.get_forward("MISSING").is_err());
    assert!(ctx.get_surface("MISSING").is_err());
    assert!(ctx.get_price("MISSING").is_err());
    assert!(ctx.get_series("MISSING").is_err());
    assert!(ctx.get_credit_index("MISSING").is_err());
    assert!(ctx.get_inflation_index("MISSING").is_err());
    assert!(ctx.get_inflation_index("MISSING").is_err());
    assert!(ctx.dividends_iter().all(|(id, _)| id.as_str() != "MISSING"));
    assert!(ctx.dividends_iter().all(|(id, _)| id.as_str() != "MISSING"));

    // Type mismatch cases (ensure the "mismatch" branches are exercised)
    assert!(ctx.get_forward("USD-OIS").is_err());
    assert!(ctx.get_discount("USD-LIBOR").is_err());
    assert!(ctx.get_forward("USD-OIS").is_err());
    assert!(ctx.get_discount("USD-LIBOR").is_err());
}

#[test]
fn market_context_surface_and_dividends_arc_variants_preserve_identity() {
    let surface = Arc::new(sample_vol_surface());
    let dividends = Arc::new(
        DividendSchedule::new(
            "AAPL-DIVS",
            "AAPL",
            "AAPL",
            Currency::USD,
            vec![
                DividendEvent::new(
                    "distribution-1",
                    sample_base_date(),
                    sample_base_date(),
                    Money::new(1.0, Currency::USD).expect("valid money fixture"),
                )
                .unwrap(),
            ],
        )
        .expect("valid dividend schedule"),
    );

    let ctx = MarketContext::new()
        .insert_surface(Arc::clone(&surface))
        .insert_dividends(Arc::clone(&dividends));

    let got_surface = ctx.get_surface("EQ-VOL").unwrap();
    assert_eq!(got_surface.id(), surface.id());

    let got_divs = ctx
        .dividends_iter()
        .find(|(id, _)| id.as_str() == "AAPL-DIVS")
        .map(|(_, schedule)| schedule)
        .unwrap();
    assert_eq!(got_divs.get_id(), dividends.get_id());
}

#[test]
fn market_context_roll_forward_preserves_ids_and_clones_non_curves() {
    let surface = sample_vol_surface();
    let ctx = MarketContext::new()
        .insert(sample_discount_curve("USD-OIS"))
        .expect("insert market curve")
        .insert(sample_forward_curve("USD-LIBOR"))
        .expect("insert market curve")
        .insert(sample_hazard_curve("CDX"))
        .expect("insert market curve")
        .insert(sample_inflation_curve("USD-CPI"))
        .expect("insert market curve")
        .insert(sample_base_correlation_curve("CDX-BC"))
        .expect("insert market curve")
        .insert_surface(surface)
        .insert_price("EQ-SPOT", MarketScalar::unitless(1.0).unwrap())
        .insert_fx(sample_fx_matrix());

    let before_base = ctx.get_discount("USD-OIS").unwrap().base_date();
    let rolled = ctx
        .condition(before_base + time::Duration::days(30))
        .expect("condition should succeed");

    // Original unchanged
    assert_eq!(
        ctx.get_discount("USD-OIS").unwrap().base_date(),
        before_base
    );

    // IDs preserved and base date advanced in rolled context
    assert_eq!(
        rolled.get_discount("USD-OIS").unwrap().id().as_str(),
        "USD-OIS"
    );
    assert_ne!(
        rolled.get_discount("USD-OIS").unwrap().base_date(),
        before_base
    );

    // Base correlation curves are passed through without "rolling" logic (still available, same id)
    assert_eq!(
        rolled.get_base_correlation("CDX-BC").unwrap().id().as_str(),
        "CDX-BC"
    );

    // Non-curve data is preserved
    assert!(rolled.fx().is_some());
    assert!(rolled.get_surface("EQ-VOL").is_ok());
    assert!(rolled.get_price("EQ-SPOT").is_ok());

    // Curve count should be unchanged across roll
    assert_eq!(rolled.stats().total_curves, ctx.stats().total_curves);
}

#[test]
fn market_context_bump_fx_spot_error_and_success_paths() {
    let date = sample_base_date();

    // Error when no FX matrix is present
    let ctx = MarketContext::new();
    assert!(
        ctx.bump([MarketBump::FxPct {
            base: Currency::USD,
            quote: Currency::EUR,
            pct: 1.0,
            as_of: date,
            policy: finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
        }])
        .is_err()
    );

    // Success path with a static provider
    let ctx = MarketContext::new().insert_fx(sample_fx_matrix());
    let before = ctx
        .fx()
        .unwrap()
        .rate(finstack_quant_core::money::fx::FxQuery::new(
            Currency::USD,
            Currency::EUR,
            date,
            FxConversionPolicy::CashflowDate,
        ))
        .unwrap()
        .rate;

    let bumped = ctx
        .bump([MarketBump::FxPct {
            base: Currency::USD,
            quote: Currency::EUR,
            pct: 10.0,
            as_of: date,
            policy: finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
        }])
        .unwrap();
    let after = bumped
        .fx()
        .unwrap()
        .rate(finstack_quant_core::money::fx::FxQuery::new(
            Currency::USD,
            Currency::EUR,
            date,
            FxConversionPolicy::CashflowDate,
        ))
        .unwrap()
        .rate;

    assert!((after - before * 1.10).abs() < 1e-12);
}

#[test]
fn market_context_bumps_inflation_triangular_key_rate_branch() {
    let ctx = MarketContext::new()
        .insert(sample_inflation_curve("USD-CPI"))
        .expect("insert market curve");

    let orig = ctx.get_inflation_curve("USD-CPI").unwrap();
    let orig_levels = orig.cpi_levels().to_vec();

    let bumped = ctx
        .bump([MarketBump::InflationCurve {
            id: CurveId::from("USD-CPI"),
            spec: BumpSpec::triangular_key_rate_bucket_bp(Some(0.0), 1.0, Some(2.0), 1.0), // 1bp => +0.0001 fraction
        }])
        .unwrap();
    let bumped_inf = bumped.get_inflation_curve("USD-CPI").unwrap();
    let bumped_levels = bumped_inf.cpi_levels();

    // A 1bp annualized zero-rate shift at one year adds base CPI * 1bp.
    assert!((bumped_levels[1] - (orig_levels[1] + orig.base_cpi() * 0.0001)).abs() < 1e-9);
    // Other points unchanged
    assert!((bumped_levels[0] - orig_levels[0]).abs() < 1e-12);
    assert!((bumped_levels[2] - orig_levels[2]).abs() < 1e-12);
}

#[test]
fn market_context_apply_bumps_exercises_all_variants() {
    let date = sample_base_date();

    let ctx = MarketContext::new()
        .insert(sample_discount_curve("USD-OIS"))
        .expect("insert market curve")
        .insert(sample_base_correlation_curve("CDX-BC"))
        .expect("insert market curve")
        .insert_surface(sample_vol_surface())
        .insert_fx(sample_fx_matrix());

    let df_before = ctx.get_discount("USD-OIS").unwrap().df(2.0);
    let fx_before = ctx
        .fx()
        .unwrap()
        .rate(finstack_quant_core::money::fx::FxQuery::new(
            Currency::USD,
            Currency::EUR,
            date,
            FxConversionPolicy::CashflowDate,
        ))
        .unwrap()
        .rate;

    let surface_before = ctx.get_surface("EQ-VOL").unwrap();
    let vol_before = surface_node(&surface_before, 0.5, 1.0);
    let bc_before = ctx.get_base_correlation("CDX-BC").unwrap().correlations()[0];

    let bumps = vec![
        // Curve bump
        MarketBump::DiscountCurve {
            id: CurveId::from("USD-OIS"),
            spec: BumpSpec::parallel_bp(25.0),
        },
        // FX bump (pct)
        MarketBump::FxPct {
            base: Currency::USD,
            quote: Currency::EUR,
            pct: 10.0,
            as_of: date,
            policy: finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
        },
        // Vol surface bucket bump: filter a single bucket so we hit the filtered path
        MarketBump::VolBucketPct {
            vol_surface_id: CurveId::from("EQ-VOL"),
            expiries: Some(vec![0.5]),
            secondary_values: Some(vec![1.0]),
            pct: 10.0,
        },
        // Base correlation bucket bump
        MarketBump::BaseCorrBucketPts {
            surface_id: CurveId::from("CDX-BC"),
            detachments: Some(vec![3.0]),
            points: 0.02,
        },
    ];

    let bumped = ctx.bump(bumps).unwrap();

    // Curve bumped
    let df_after = bumped.get_discount("USD-OIS").unwrap().df(2.0);
    assert_ne!(df_after, df_before);

    // FX bumped
    let fx_after = bumped
        .fx()
        .unwrap()
        .rate(finstack_quant_core::money::fx::FxQuery::new(
            Currency::USD,
            Currency::EUR,
            date,
            FxConversionPolicy::CashflowDate,
        ))
        .unwrap()
        .rate;
    assert!((fx_after - fx_before * 1.10).abs() < 1e-12);

    // Vol bucket bumped at (0.5, 1.0); non-bucket cells should remain unchanged.
    let surface_after = bumped.get_surface("EQ-VOL").unwrap();
    let vol_after = surface_node(&surface_after, 0.5, 1.0);
    assert!((vol_after - vol_before * 1.10).abs() < 1e-12);
    let vol_other_before = surface_node(&surface_before, 0.25, 0.9);
    let vol_other_after = surface_node(&surface_after, 0.25, 0.9);
    assert!((vol_other_after - vol_other_before).abs() < 1e-12);

    // Base correlation bumped (first point matches 3.0 detachment in test helper curve)
    let bc_after = bumped
        .get_base_correlation("CDX-BC")
        .unwrap()
        .correlations()[0];
    assert!((bc_after - (bc_before + 0.02)).abs() < 1e-12);

    // Stats display covered
    let _ = format!("{}", bumped.stats());
}

#[test]
fn market_context_insert_and_stats_setters_cover_remaining_paths() {
    // Cover insert_surface(by value), insert_dividends(by value), insert_fx/insert_fx_mut,
    // insert_credit_index_mut and the mutable setters/iterators in stats.rs.
    let date = sample_base_date();

    let surface_by_value = {
        use finstack_quant_core::market_data::surfaces::{
            VolInterpolationMode, VolQuoteType, VolSurfaceAxis,
        };
        finstack_quant_core::market_data::surfaces::VolSurface::builder("IR-VOL")
            .expiries(&[1.0, 2.0])
            .secondary_values(&[90.0, 100.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.2, 0.2])
            .row(&[0.2, 0.2])
            .build()
            .unwrap()
    };

    let dividends_by_value = DividendSchedule::new(
        "MSFT-DIVS",
        "MSFT",
        "MSFT",
        Currency::USD,
        vec![
            DividendEvent::new(
                "distribution-1",
                date,
                date,
                Money::new(0.5, Currency::USD).expect("valid money fixture"),
            )
            .unwrap(),
        ],
    )
    .expect("valid dividend schedule");

    let hazard = Arc::new(sample_hazard_curve("CDX"));
    let base_corr = Arc::new(sample_base_correlation_curve("CDX-BC"));
    let credit_index = CreditIndexData::builder()
        .num_constituents(2)
        .recovery_rate(0.4)
        .index_credit_curve(hazard)
        .base_correlation_curve(base_corr)
        .build()
        .unwrap();

    let mut ctx = MarketContext::new()
        .insert(sample_discount_curve("USD-OIS"))
        .expect("insert market curve")
        .insert_surface(surface_by_value)
        .insert_dividends(dividends_by_value)
        .insert_fx(sample_fx_matrix());

    // insert_credit_index + insert_fx
    ctx = ctx
        .insert(Arc::clone(credit_index.index_credit_curve()))
        .expect("insert market curve")
        .insert(Arc::clone(credit_index.base_correlation_curve()))
        .expect("insert market curve")
        .insert_credit_index("CDX", credit_index)
        .expect("canonical credit index")
        .insert_fx(sample_fx_matrix());

    // scalars / series / indices / dividends
    ctx = ctx.insert_price("PX", MarketScalar::unitless(42.0).unwrap());

    let series = ScalarTimeSeries::new(
        "TS-2",
        vec![(date, 1.0), (date + time::Duration::days(1), 2.0)],
        None,
        SeriesInterpolation::Linear,
        SeriesExtrapolation::Error,
    )
    .unwrap();
    ctx = ctx.insert_series(series);

    let idx = Arc::new(
        InflationIndex::new(
            "US-CPI",
            vec![InflationObservation {
                reference_month: Date::from_calendar_date(date.year(), date.month(), 1).unwrap(),
                value: 100.0,
                available_on: date + time::Duration::days(40),
            }],
            Currency::USD,
            date + time::Duration::days(60),
        )
        .unwrap(),
    );
    ctx = ctx.insert_inflation_index(idx);

    let divs = Arc::new(
        DividendSchedule::new(
            "AAPL-DIVS",
            "AAPL",
            "AAPL",
            Currency::USD,
            vec![
                DividendEvent::new(
                    "distribution-1",
                    date,
                    date,
                    Money::new(1.0, Currency::USD).expect("valid money fixture"),
                )
                .unwrap(),
            ],
        )
        .expect("valid dividend schedule"),
    );
    ctx = ctx.insert_dividends(divs);

    assert_eq!(ctx.prices().count(), 1);
    assert_eq!(ctx.series_iter().count(), 1);
    assert_eq!(ctx.inflation_indices_iter().count(), 1);
    assert_eq!(ctx.dividends_iter().count(), 2); // MSFT-DIVS + AAPL-DIVS

    let stats = ctx.stats();
    assert!(stats.total_curves >= 1);
    assert!(stats.has_fx);
    assert!(stats.surface_count >= 1);
}

#[test]
fn market_context_bump_more_curve_types_and_error_paths() {
    // Cover additional bump branches: forward multiplicative, hazard, inflation parallel, base correlation.
    let ctx = MarketContext::new()
        .insert(sample_discount_curve("USD-OIS"))
        .expect("insert market curve")
        .insert(sample_forward_curve("USD-LIBOR"))
        .expect("insert market curve")
        .insert(sample_hazard_curve("CDX"))
        .expect("insert market curve")
        .insert(sample_inflation_curve("USD-CPI"))
        .expect("insert market curve")
        .insert(sample_base_correlation_curve("CDX-BC"))
        .expect("insert market curve")
        .insert_surface(sample_vol_surface());

    let df_before = ctx.get_discount("USD-OIS").unwrap().df(2.0);
    let fwd_before = ctx.get_forward("USD-LIBOR").unwrap().df(2.0);
    let haz_before = ctx.get_hazard("CDX").unwrap().hazard_rate(5.0);
    let cpi_before = ctx.get_inflation_curve("USD-CPI").unwrap().cpi_levels()[1];
    let bc_before = ctx.get_base_correlation("CDX-BC").unwrap().correlations()[0];

    let bumped = ctx
        .bump([
            MarketBump::DiscountCurve {
                id: CurveId::from("USD-OIS"),
                spec: BumpSpec::parallel_bp(10.0),
            },
            MarketBump::ForwardCurve {
                id: CurveId::from("USD-LIBOR"),
                spec: BumpSpec::parallel_bp(10.0),
            },
            MarketBump::HazardCurve {
                id: CurveId::from("CDX"),
                spec: BumpSpec::parallel_bp(5.0),
            },
            MarketBump::InflationCurve {
                id: CurveId::from("USD-CPI"),
                spec: BumpSpec::inflation_shift_pct(2.0),
            },
            MarketBump::BaseCorrelation {
                id: CurveId::from("CDX-BC"),
                spec: BumpSpec {
                    mode: BumpMode::Additive,
                    units: BumpUnits::Fraction,
                    value: 0.10,
                    bump_type: BumpType::Parallel,
                },
            },
        ])
        .unwrap();

    assert_ne!(bumped.get_discount("USD-OIS").unwrap().df(2.0), df_before);
    assert_ne!(bumped.get_forward("USD-LIBOR").unwrap().df(2.0), fwd_before);
    assert_ne!(
        bumped.get_hazard("CDX").unwrap().hazard_rate(5.0),
        haz_before
    );
    assert_ne!(
        bumped.get_inflation_curve("USD-CPI").unwrap().cpi_levels()[1],
        cpi_before
    );
    assert_ne!(
        bumped
            .get_base_correlation("CDX-BC")
            .unwrap()
            .correlations()[0],
        bc_before
    );

    // Error path: attempting to apply a key-rate bump to a VolSurface via ctx.bump should fail
    assert!(
        ctx.bump([MarketBump::VolSurface {
            id: CurveId::from("EQ-VOL"),
            spec: BumpSpec::triangular_key_rate_bucket_bp(Some(0.25), 0.5, Some(1.0), 1.0),
        }])
        .is_err()
    );
}

#[test]
fn curve_storage_from_impls_and_variant_accessors() {
    let disc = sample_discount_curve("USD-OIS");
    let fwd = sample_forward_curve("USD-LIBOR");
    let haz = sample_hazard_curve("CDX");
    let inf = sample_inflation_curve("USD-CPI");
    let bc = sample_base_correlation_curve("CDX-BC");

    let s_disc: CurveStorage = disc.into();
    assert_eq!(s_disc.id().as_str(), "USD-OIS");
    assert!(s_disc.discount().is_some());
    assert!(s_disc.forward().is_none());
    assert!(s_disc.hazard().is_none());
    assert!(s_disc.inflation().is_none());
    assert!(s_disc.base_correlation().is_none());

    let s_fwd: CurveStorage = Arc::new(fwd).into();
    assert_eq!(s_fwd.id().as_str(), "USD-LIBOR");
    assert!(s_fwd.discount().is_none());
    assert!(s_fwd.forward().is_some());

    let s_haz: CurveStorage = haz.into();
    assert_eq!(s_haz.id().as_str(), "CDX");
    assert!(s_haz.hazard().is_some());

    let s_inf: CurveStorage = Arc::new(inf).into();
    assert_eq!(s_inf.id().as_str(), "USD-CPI");
    assert!(s_inf.inflation().is_some());

    let s_bc: CurveStorage = bc.into();
    assert_eq!(s_bc.id().as_str(), "CDX-BC");
    assert!(s_bc.base_correlation().is_some());
}

#[test]
fn curve_storage_arc_from_impls_and_curve_type_coverage() {
    let disc = Arc::new(sample_discount_curve("USD-OIS"));
    let fwd = Arc::new(sample_forward_curve("USD-LIBOR"));
    let haz = Arc::new(sample_hazard_curve("CDX"));
    let inf = Arc::new(sample_inflation_curve("USD-CPI"));
    let bc = Arc::new(sample_base_correlation_curve("CDX-BC"));

    let s_disc: CurveStorage = Arc::clone(&disc).into();
    assert!(Arc::ptr_eq(s_disc.discount().unwrap(), &disc));
    assert_eq!(s_disc.curve_type(), "Discount");

    let s_fwd: CurveStorage = Arc::clone(&fwd).into();
    assert!(Arc::ptr_eq(s_fwd.forward().unwrap(), &fwd));
    assert_eq!(s_fwd.curve_type(), "Forward");

    let s_haz: CurveStorage = Arc::clone(&haz).into();
    assert!(Arc::ptr_eq(s_haz.hazard().unwrap(), &haz));
    assert_eq!(s_haz.curve_type(), "Hazard");

    let s_inf: CurveStorage = Arc::clone(&inf).into();
    assert!(Arc::ptr_eq(s_inf.inflation().unwrap(), &inf));
    assert_eq!(s_inf.curve_type(), "Inflation");

    let s_bc: CurveStorage = Arc::clone(&bc).into();
    assert!(Arc::ptr_eq(s_bc.base_correlation().unwrap(), &bc));
    assert_eq!(s_bc.curve_type(), "BaseCorrelation");
}

#[test]
fn market_bump_filters_reject_typos_and_allow_intentional_omission() {
    use serde_json::{from_value, json};

    let mut input = json!({"type": "vol_bucket_pct", "vol_surface_id": "EQ-VOL", "pct": 10.0});
    let all = from_value::<MarketBump>(input.clone()).unwrap();
    for typo in ["expiry", "secondary_value"] {
        let mut malformed = input.clone();
        malformed[typo] = json!([1.0]);
        let err = from_value::<MarketBump>(malformed).unwrap_err();
        assert!(err.to_string().contains(typo), "{err}");
    }
    input["expiries"] = json!([1.0]);
    let one_row = from_value::<MarketBump>(input).unwrap();
    let ctx = MarketContext::new().insert_surface(sample_vol_surface());
    for (bump, first_multiplier) in [(all, 1.1), (one_row, 1.0)] {
        let bumped = ctx.bump([bump]).unwrap();
        let surface = bumped.get_surface("EQ-VOL").unwrap();
        assert!((surface_node(&surface, 0.5, 1.0) - 0.21 * first_multiplier).abs() < 1e-14);
        assert!((surface_node(&surface, 1.0, 1.0) - 0.19 * 1.1).abs() < 1e-14);
    }

    let malformed = json!({
        "type": "base_corr_bucket_pts", "surface_id": "CDX-BC",
        "detachment": [3.0], "points": 0.01
    });
    assert!(
        from_value::<MarketBump>(malformed)
            .unwrap_err()
            .to_string()
            .contains("detachment")
    );
    let mut nested = serde_json::to_value(MarketBump::DiscountCurve {
        id: "OIS".into(),
        spec: BumpSpec::triangular_key_rate_bucket_bp(Some(1.0), 2.0, None, 1.0),
    })
    .unwrap();
    nested["spec"]["bump_type"]["triangular_key_rate"]["next_buket"] = json!(3.0);
    assert!(
        from_value::<MarketBump>(nested)
            .unwrap_err()
            .to_string()
            .contains("next_buket")
    );
}

#[test]
fn market_context_apply_bumps_additional_branches_and_errors() {
    let date = sample_base_date();

    // FxPct error branch (missing FX)
    let ctx = MarketContext::new()
        .insert(sample_discount_curve("USD-OIS"))
        .expect("insert market curve");
    assert!(
        ctx.bump([MarketBump::FxPct {
            base: Currency::USD,
            quote: Currency::EUR,
            pct: 1.0,
            as_of: date,
            policy: finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
        }])
        .is_err()
    );

    // VolBucketPct with no filters ("all buckets") path
    let surface = sample_vol_surface();
    let base_vol = surface_node(&surface, 0.5, 1.0);
    let ctx = MarketContext::new().insert_surface(surface);
    let bumped = ctx
        .bump([MarketBump::VolBucketPct {
            vol_surface_id: CurveId::from("EQ-VOL"),
            expiries: None,
            secondary_values: None,
            pct: 10.0,
        }])
        .unwrap();
    let bumped_surface = bumped.get_surface("EQ-VOL").unwrap();
    let bumped_vol = surface_node(&bumped_surface, 0.5, 1.0);
    // Canonical VolBucketPct semantics are MULTIPLICATIVE (vol × (1 + pct/100)),
    // matching the filtered path and the scenarios adapter preview
    // .
    assert!((bumped_vol - base_vol * 1.10).abs() < 1e-12);

    // VolBucketPct missing surface error branch
    let ctx = MarketContext::new();
    assert!(
        ctx.bump([MarketBump::VolBucketPct {
            vol_surface_id: CurveId::from("MISSING-VOL"),
            expiries: Some(vec![0.5]),
            secondary_values: Some(vec![1.0]),
            pct: 1.0,
        }])
        .is_err()
    );

    // BaseCorrBucketPts "all buckets" (detachments None) path
    let ctx = MarketContext::new()
        .insert(sample_base_correlation_curve("CDX-BC"))
        .expect("insert market curve");
    let before = ctx.get_base_correlation("CDX-BC").unwrap().correlations()[0];
    let bumped = ctx
        .bump([MarketBump::BaseCorrBucketPts {
            surface_id: CurveId::from("CDX-BC"),
            detachments: None,
            points: 0.01,
        }])
        .unwrap();
    let after = bumped
        .get_base_correlation("CDX-BC")
        .unwrap()
        .correlations()[0];
    assert!((after - (before + 0.01)).abs() < 1e-12);

    // BaseCorrBucketPts missing curve error branch
    let ctx = MarketContext::new();
    assert!(
        ctx.bump([MarketBump::BaseCorrBucketPts {
            surface_id: CurveId::from("MISSING-BC"),
            detachments: None,
            points: 0.01,
        }])
        .is_err()
    );
}

#[test]
fn market_context_clone_thread_safe_smoke() {
    // MarketContext is cheap to clone and safe to use across threads when wrapped in Arc.
    let ctx = MarketContext::new()
        .insert(sample_discount_curve("USD-OIS"))
        .expect("insert market curve");
    let cloned = ctx;

    let handle = std::thread::spawn(move || {
        // basic lookup on another thread
        cloned.get_discount("USD-OIS").is_ok()
    });

    assert!(handle.join().expect("thread should join"));
}

#[test]
fn discount_stress_and_invalid_bumps_preserve_scratch_restoration() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};

    let curve = DiscountCurve::builder("OIS")
        .base_date(sample_base_date())
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots([(0.0, 1.0), (0.5, 0.999), (1.0, 0.998)])
        .build()
        .unwrap();
    let mut context = MarketContext::new()
        .insert(curve.clone())
        .expect("insert market curve");
    for spec in [
        BumpSpec::parallel_bp(f64::NAN),
        BumpSpec::parallel_bp(-1e308),
    ] {
        assert!(
            context
                .bump([MarketBump::DiscountCurve {
                    id: "OIS".into(),
                    spec
                }])
                .is_err()
        );
        assert!(
            context
                .apply_curve_bump_in_place(&"OIS".into(), spec)
                .is_err()
        );
        let unchanged = context.get_discount("OIS").unwrap();
        assert_eq!(unchanged.id(), curve.id());
        assert_eq!(unchanged.dfs(), curve.dfs());
        for t in [0.0, 0.25, 0.5, 0.75, 1.0] {
            assert_eq!(unchanged.df(t).unwrap(), curve.df(t).unwrap());
        }
    }
    let token = context
        .apply_curve_bump_in_place(&"OIS".into(), BumpSpec::parallel_bp(-100.0))
        .unwrap();
    assert!(context.get_discount("OIS").unwrap().df(1.0).unwrap() > 1.0);
    context.revert_scratch_bump(token).unwrap();
    assert_eq!(context.get_discount("OIS").unwrap().dfs(), curve.dfs());
}

#[test]
fn inflation_bumps_match_direct_curve_and_context_entry_points() {
    use finstack_quant_core::market_data::bumps::{BumpMode, BumpType, BumpUnits, Bumpable};
    use finstack_quant_core::market_data::term_structures::InflationCurve;
    let curve = InflationCurve::builder("CPI")
        .base_date(sample_base_date())
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([
            (0.0, 300.0),
            (2.5, 306.0),
            (5.0, 312.0),
            (7.5, 318.0),
            (10.0, 324.0),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .build()
        .unwrap();
    let context = MarketContext::new()
        .insert(curve.clone())
        .expect("insert market curve");
    for (mode, units, value) in [
        (BumpMode::Additive, BumpUnits::RateBp, 100.0),
        (BumpMode::Additive, BumpUnits::Percent, -0.5),
        (BumpMode::Additive, BumpUnits::Fraction, 0.01),
        (BumpMode::Multiplicative, BumpUnits::Factor, 1.01),
    ] {
        for bump_type in [
            BumpType::Parallel,
            BumpType::TriangularKeyRate {
                prev_bucket: Some(0.0),
                target_bucket: 5.0,
                next_bucket: Some(10.0),
            },
        ] {
            let spec = BumpSpec {
                mode,
                units,
                value,
                bump_type,
            };
            let direct = curve.apply_bump(spec).unwrap();
            let mut bumped = context
                .bump([MarketBump::InflationCurve {
                    id: "CPI".into(),
                    spec,
                }])
                .unwrap();
            assert_eq!(
                direct.cpi_levels(),
                bumped.get_inflation_curve("CPI").unwrap().cpi_levels()
            );
            assert_eq!(
                bumped.get_inflation_curve("CPI").unwrap().id().as_str(),
                "CPI"
            );
            let token = bumped
                .apply_curve_bump_in_place(&"CPI".into(), spec)
                .unwrap();
            let twice = direct.apply_bump(spec).unwrap();
            assert_eq!(
                twice.cpi_levels(),
                bumped.get_inflation_curve("CPI").unwrap().cpi_levels()
            );
            bumped.revert_scratch_bump(token).unwrap();
            assert_eq!(
                direct.cpi_levels(),
                bumped.get_inflation_curve("CPI").unwrap().cpi_levels()
            );
        }
    }
    let spec = BumpSpec::triangular_key_rate_bucket_bp(Some(6.0), 5.0, Some(10.0), 100.0);
    assert!(curve.apply_bump(spec).is_err());
    assert!(
        context
            .bump([MarketBump::InflationCurve {
                id: "CPI".into(),
                spec
            }])
            .is_err()
    );
}

/// `len()` counts every store, including the FX matrix and dividend
/// schedules; `is_empty()` agrees with it (dividends included).
#[test]
fn market_context_len_counts_fx_and_dividends() {
    let empty = MarketContext::new();
    assert_eq!(empty.len(), 0);
    assert!(empty.is_empty());

    let fx_only = MarketContext::new().insert_fx(sample_fx_matrix());
    assert_eq!(fx_only.len(), 1);
    assert!(!fx_only.is_empty());

    let dividends = DividendSchedule::new("AAPL-DIVS", "AAPL", "AAPL", Currency::USD, vec![])
        .expect("empty dividend schedule");
    let dividends_only = MarketContext::new().insert_dividends(dividends);
    assert_eq!(dividends_only.len(), 1);
    assert!(
        !dividends_only.is_empty(),
        "dividends-only context is not empty"
    );

    let mixed = MarketContext::new()
        .insert(sample_discount_curve("USD-OIS"))
        .expect("insert market curve")
        .insert_fx(sample_fx_matrix());
    assert_eq!(mixed.len(), 2);
}

#[test]
fn overnight_retention_is_atomic_and_survives_persistence() {
    use finstack_quant_core::market_data::term_structures::OvernightProjection;
    for alias in ["PROJ", "OIS"] {
        let mut original = MarketContext::new();
        original
            .insert_discount_with_projection(
                Arc::new(sample_discount_curve("OIS")),
                Some(OvernightProjection {
                    index_id: "SOFR".into(),
                    projection_curve_id: alias.into(),
                }),
            )
            .unwrap();
        let before = serde_json::to_value(&original).unwrap();
        for (source, forward) in [(true, true), (true, false), (false, true), (false, false)] {
            let mut market = original.clone();
            let mut visits = Vec::new();
            let result = market.retain_curves_mut(|id, _| {
                visits.push(id.clone());
                if id.as_str() == "OIS" {
                    source
                } else {
                    forward
                }
            });
            if alias != "OIS" && source != forward {
                let msg = result.unwrap_err().to_string();
                assert!(msg.contains("OIS") && msg.contains("PROJ"));
                assert_eq!(serde_json::to_value(&market).unwrap(), before);
            } else {
                result.unwrap();
                let restored: MarketContext =
                    serde_json::from_value(serde_json::to_value(&market).unwrap()).unwrap();
                for ctx in [&market, &restored] {
                    assert_eq!(ctx.contains("OIS"), source);
                    assert_eq!(ctx.contains(alias), source);
                    assert_eq!(
                        ctx.get_overnight_projection_source(&alias.into()).is_some(),
                        source
                    );
                    if source {
                        assert_eq!(
                            ctx.get_discount("OIS").unwrap().df(1.).unwrap(),
                            original.get_discount("OIS").unwrap().df(1.).unwrap()
                        );
                        if alias != "OIS" {
                            assert_eq!(
                                ctx.get_forward(alias).unwrap().df(1.).unwrap(),
                                ctx.get_discount("OIS").unwrap().df(1.).unwrap()
                            );
                        }
                    }
                }
            }
            visits.sort();
            assert_eq!(
                visits,
                if alias == "OIS" {
                    vec![CurveId::from("OIS")]
                } else {
                    vec!["OIS".into(), "PROJ".into()]
                }
            );
        }
    }
}

#[test]
fn overnight_replacement_respects_explicit_and_conditioned_roles() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::{
        DiscountCurve, RateCalibrationCurveRole as Role, RateCalibrationMethod,
        RateCalibrationRecipe,
    };
    let calibrated = |role| {
        DiscountCurve::builder("OIS")
            .base_date(sample_base_date())
            .day_count(DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .knots([(0., 1.), (5., 0.8)])
            .rate_calibration(RateCalibrationRecipe {
                execution: None,
                currency: Currency::USD,
                method: RateCalibrationMethod::Bootstrap,
                curve_day_count: DayCount::Act365F,
                ois_compounding: None,
                role,
                quotes: vec![],
            })
            .build()
            .unwrap()
    };
    let linked = |alias: &str, index: &str| {
        calibrated(Role::LinkedOvernight {
            discount_curve_id: "OIS".into(),
            projection_curve_id: alias.into(),
            index_id: index.into(),
        })
    };
    for alias in ["PROJ", "OIS"] {
        let original = MarketContext::new().insert(linked(alias, "SOFR")).unwrap();
        for days in [0, 30] {
            let date = sample_base_date() + time::Duration::days(days);
            let conditioned = original.condition(date).unwrap();
            let source = conditioned.get_discount("OIS").unwrap();
            assert_eq!(source.base_date(), date);
            assert_eq!(source.rate_calibration().is_some(), days == 0);
            assert_eq!(
                conditioned.get_overnight_projection_source(&alias.into()),
                Some(source.id())
            );
            if alias != "OIS" {
                let projected = conditioned.get_forward(alias).unwrap();
                assert_eq!(projected.base_date(), date);
                assert_eq!(projected.rate_calibration(), source.rate_calibration());
                let expected = (source.df(0.5).unwrap() / source.df(1.0).unwrap() - 1.0) / 0.5;
                assert!((projected.rate_between(0.5, 1.0, 0.5).unwrap() - expected).abs() < 1e-14);
            }
        }
    }
    let mut market = MarketContext::new()
        .insert(linked("PROJ", "SOFR"))
        .unwrap()
        .condition(sample_base_date() + time::Duration::days(30))
        .unwrap();
    let source = market.get_discount("OIS").unwrap();
    assert!(source.rate_calibration().is_none());
    market.insert_mut(source).unwrap();
    let moved = DiscountCurve::flat("OIS", sample_base_date(), 0.08, DayCount::Act365F).unwrap();
    market.insert_mut(moved).unwrap();
    assert!(
        (market.get_forward("PROJ").unwrap().df(1.).unwrap() - (-0.08_f64).exp()).abs() < 1e-14
    );
    market.insert_mut(linked("RENAMED", "ESTR")).unwrap();
    assert!(!market.contains("PROJ"));
    assert!(
        market
            .validate_projection_index(&"RENAMED".into(), &"SOFR".into())
            .is_err()
    );
    market.insert_mut(sample_forward_curve("OTHER")).unwrap();
    let before = serde_json::to_value(&market).unwrap();
    for (invalid, message) in [
        (
            linked("OTHER", "ESTR"),
            "OTHER conflicts with an existing curve",
        ),
        (linked("NEW", "FIXING:ESTR"), "projection index for OIS"),
    ] {
        let err = market.insert_mut(invalid).unwrap_err().to_string();
        assert!(err.contains(message), "{err}");
        assert_eq!(serde_json::to_value(&market).unwrap(), before);
    }
    let alias = market.get_forward("RENAMED").unwrap();
    assert!(market.insert_mut(alias).is_err());
    market
        .insert_mut(calibrated(Role::Discount {
            projection_curve_id: "OTHER".into(),
        }))
        .unwrap();
    assert!(!market.contains("RENAMED"));
    assert!(market.get_overnight_projections().is_empty());
}
