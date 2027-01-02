//! Serialization tests for market data types.
//!
//! This module contains serde roundtrip tests for market data types
//! that don't have their own dedicated test modules, as well as
//! cross-cutting serialization tests like MarketContext.
//!
//! Note: Curve-specific serde tests are in their respective modules
//! (curves/discount.rs, curves/forward.rs, etc.)

use finstack_quant_core::contract::{ContractError, LoadLimits};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DateExt};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::context::MarketContextState;
use finstack_quant_core::market_data::dividends::{DividendEvent, DividendSchedule};

#[test]
fn dividend_schedule_restoration_uses_validated_builder() {
    let mut wire = serde_json::json!({
        "id": "AAPL-DIVS",
        "underlying": "AAPL",
        "share_basis": "AAPL",
        "currency": "USD",
        "events": [
            {"event_id": "Q1", "ex_date": "2025-03-15", "pay_date": "2025-04-01", "amount": {"amount": "0.24", "currency": "USD"}},
            {"event_id": "Q2", "ex_date": "2025-06-15", "pay_date": "2025-07-01", "amount": {"amount": "0.25", "currency": "USD"}}
        ]
    });
    let schedule: DividendSchedule = serde_json::from_value(wire.clone()).expect("valid schedule");
    assert!(schedule.get_events()[0].get_ex_date() < schedule.get_events()[1].get_ex_date());
    let restored: DividendSchedule =
        serde_json::from_value(serde_json::to_value(&schedule).expect("serialize schedule"))
            .expect("restore schedule");
    assert_eq!(restored.get_events(), schedule.get_events());
    let mut malformed = wire.clone();
    malformed["events"].as_array_mut().unwrap().reverse();
    assert!(serde_json::from_value::<DividendSchedule>(malformed).is_err());
    let mut malformed = wire.clone();
    malformed["events"][1]["event_id"] = serde_json::json!("Q1");
    assert!(serde_json::from_value::<DividendSchedule>(malformed).is_err());
    let mut malformed = wire.clone();
    malformed["events"][0]["amount"]["currency"] = serde_json::json!("JPY");
    assert!(serde_json::from_value::<DividendSchedule>(malformed).is_err());

    wire["events"][0]["amount"]["amount"] = serde_json::json!("-0.25");
    assert!(serde_json::from_value::<DividendSchedule>(wire).is_err());
}
use super::hierarchy_json::HierarchyJson;
use finstack_quant_core::market_data::bumps::MarketDataTarget;
use finstack_quant_core::market_data::scalars::InflationIndex;
use finstack_quant_core::market_data::scalars::{
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::market_data::surfaces::SabrParameterData;
use finstack_quant_core::market_data::surfaces::{VolCube, VolSurface};
use finstack_quant_core::market_data::term_structures::BaseCorrelationCurve;
use finstack_quant_core::market_data::term_structures::CreditIndexData;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::FxQuery;
use finstack_quant_core::money::fx::{FxConfig, FxMatrix, SimpleFxProvider};
use finstack_quant_core::types::CurveId;
use std::sync::Arc;
use time::Month;

fn test_date() -> Date {
    Date::from_calendar_date(2025, Month::January, 15).unwrap()
}

#[test]
fn market_context_snapshot_propagates_unstable_fx_revision_errors() {
    use finstack_quant_core::money::fx::{FxConversionPolicy, FxProvider};
    use std::sync::atomic::{AtomicU64, Ordering};

    struct UpdatingSnapshotProvider(AtomicU64);

    impl FxProvider for UpdatingSnapshotProvider {
        fn rate(
            &self,
            _from: Currency,
            _to: Currency,
            _on: Date,
            _policy: FxConversionPolicy,
        ) -> finstack_quant_core::Result<f64> {
            Ok(0.9)
        }

        fn get_revision(&self) -> Option<u64> {
            Some(self.0.load(Ordering::SeqCst))
        }

        fn snapshot(
            &self,
        ) -> finstack_quant_core::Result<Option<finstack_quant_core::money::fx::FxProviderSnapshot>>
        {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(Some(finstack_quant_core::money::fx::FxProviderSnapshot {
                quotes: vec![(Currency::USD, Currency::EUR, 0.9)],
                pinned_quotes: vec![],
            }))
        }
    }

    let matrix = FxMatrix::with_config(
        Arc::new(UpdatingSnapshotProvider(AtomicU64::new(0))),
        FxConfig::new(Some(Currency::USD)),
    )
    .expect("valid FX config");
    let market = MarketContext::new().insert_fx(matrix);
    let error = MarketContextState::try_from(&market).expect_err("unstable FX snapshot");
    assert!(
        error
            .to_string()
            .contains("changed repeatedly during snapshot capture")
    );
    let error = serde_json::to_string(&market).expect_err("serde must propagate snapshot failure");
    assert!(
        error
            .to_string()
            .contains("changed repeatedly during snapshot capture")
    );
}

// VolSurface Tests

#[test]
fn vol_surface_roundtrip() {
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurfaceAxis,
    };
    let surface = VolSurface::builder("EQ-VOL")
        .expiries(&[1.0, 2.0])
        .secondary_values(&[90.0, 100.0, 110.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.2, 0.21, 0.22])
        .row(&[0.19, 0.2, 0.21])
        .build()
        .unwrap();

    let json = serde_json::to_string_pretty(&surface).unwrap();
    let deserialized: VolSurface = serde_json::from_str(&json).unwrap();

    assert_eq!(deserialized.id(), surface.id());
    assert_eq!(deserialized.expiries(), surface.expiries());
    assert_eq!(deserialized.secondary_values(), surface.secondary_values());
    assert_eq!(deserialized.grid_shape(), surface.grid_shape());
}

// ScalarTimeSeries Tests

#[test]
fn scalar_time_series_roundtrip() {
    let d1 = Date::from_calendar_date(2024, Month::January, 31).unwrap();
    let d2 = Date::from_calendar_date(2024, Month::February, 29).unwrap();

    let series = ScalarTimeSeries::new(
        "VOL-TS",
        vec![(d1, 0.2), (d2, 0.25)],
        None,
        SeriesInterpolation::Linear,
        SeriesExtrapolation::Error,
    )
    .unwrap();

    let json = serde_json::to_string_pretty(&series).unwrap();
    let deserialized: ScalarTimeSeries = serde_json::from_str(&json).unwrap();

    assert_eq!(deserialized.id(), series.id());
    assert_eq!(deserialized.observations(), series.observations());
}

// InflationIndex Tests

#[test]
fn inflation_index_roundtrip() {
    use finstack_quant_core::market_data::scalars::{
        InflationExpectedRelease, InflationObservation,
    };

    let d1 = Date::from_calendar_date(2024, Month::January, 1).unwrap();
    let d2 = Date::from_calendar_date(2024, Month::February, 1).unwrap();
    let d3 = Date::from_calendar_date(2024, Month::March, 1).unwrap();
    let cutoff = Date::from_calendar_date(2024, Month::March, 15).unwrap();

    let index = InflationIndex::new(
        "US-CPI",
        vec![
            InflationObservation {
                reference_month: d1,
                value: 300.0,
                available_on: Date::from_calendar_date(2024, Month::February, 13).unwrap(),
            },
            InflationObservation {
                reference_month: d2,
                value: 301.5,
                available_on: Date::from_calendar_date(2024, Month::March, 12).unwrap(),
            },
        ],
        super::test_helpers::sample_cpi_series(),
        cutoff,
    )
    .unwrap()
    .with_expected_releases(vec![InflationExpectedRelease {
        reference_month: d3,
        expected_release: Date::from_calendar_date(2024, Month::April, 10).unwrap(),
        known_on: cutoff,
    }])
    .unwrap();

    let json = serde_json::to_string_pretty(&index).unwrap();
    let deserialized: InflationIndex = serde_json::from_str(&json).unwrap();

    assert_eq!(deserialized.id(), index.id());
    assert_eq!(deserialized.currency(), index.currency());
    assert_eq!(deserialized.knowledge_date(), index.knowledge_date());
    assert_eq!(deserialized.observations(), index.observations());
    assert_eq!(
        deserialized.get_expected_releases(),
        index.get_expected_releases()
    );
}

// MarketContext Tests

#[test]
fn market_context_roundtrip() {
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(test_date())
        .knots([(0.0, 1.0), (5.0, 0.9)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let forward = ForwardCurve::builder("USD-SOFR")
        .base_date(test_date())
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .knots([(0.0, 1.0), (5.0, 0.84)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let surface = {
        use finstack_quant_core::market_data::surfaces::{
            VolInterpolationMode, VolQuoteType, VolSurfaceAxis,
        };
        VolSurface::builder("VOL")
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

    let dividends = DividendSchedule::new(
        "AAPL-DIVS",
        "AAPL",
        "AAPL",
        Currency::USD,
        vec![
            DividendEvent::new(
                "distribution-1",
                test_date(),
                test_date(),
                Money::new(1.0, Currency::USD).expect("valid money fixture"),
            )
            .unwrap(),
        ],
    )
    .expect("valid dividend schedule");

    let fx_provider = Arc::new(SimpleFxProvider::new());
    fx_provider
        .set_quotes(&[(Currency::USD, Currency::EUR, 1.1)])
        .expect("valid test quote");
    let fx = FxMatrix::with_config(fx_provider, FxConfig::new(Some(Currency::USD)))
        .expect("valid FxConfig");

    let ctx = MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert(forward)
        .expect("insert market curve")
        .insert_surface(surface)
        .insert_dividends(dividends)
        .insert_fx(fx);

    let json = serde_json::to_string_pretty(&ctx).unwrap();
    let deserialized: MarketContext = serde_json::from_str(&json).unwrap();

    assert!(deserialized.get_discount("USD-OIS").is_ok());
    assert!(deserialized.get_forward("USD-SOFR").is_ok());
    assert!(deserialized.get_surface("VOL").is_ok());
    assert!(
        deserialized
            .dividends_iter()
            .any(|(id, _)| id.as_str() == "AAPL-DIVS")
    );
    assert!(deserialized.fx().is_some());
}

#[test]
fn market_context_roundtrip_preserves_hierarchy() {
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(test_date())
        .knots([(0.0, 1.0), (5.0, 0.9)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let hierarchy = HierarchyJson::default()
        .add_node("Rates/USD/OIS")
        .targets([MarketDataTarget::DiscountCurve(CurveId::from("USD-OIS"))])
        .add_node("Rates/EUR/ESTR")
        .targets([MarketDataTarget::DiscountCurve(CurveId::from("EUR-ESTR"))])
        .build()
        .unwrap();

    let mut ctx = MarketContext::new()
        .insert(discount)
        .expect("insert market curve");
    ctx.set_hierarchy(hierarchy);

    let json = serde_json::to_string_pretty(&ctx).unwrap();
    let deserialized: MarketContext = serde_json::from_str(&json).unwrap();

    let hierarchy = deserialized
        .hierarchy()
        .expect("hierarchy should survive MarketContext serde round-trip");
    let path: Vec<String> = vec!["Rates".into(), "EUR".into(), "ESTR".into()];
    assert_eq!(
        hierarchy.get_node(&path).expect("EUR node").targets(),
        &[MarketDataTarget::DiscountCurve(CurveId::from("EUR-ESTR"))]
    );
}

#[test]
fn market_context_requires_hierarchy_key_and_accepts_explicit_null() {
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(test_date())
        .knots([(0.0, 1.0), (5.0, 0.9)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let state = MarketContextState::try_from(
        &MarketContext::new()
            .insert(discount)
            .expect("insert market curve"),
    )
    .expect("coherent market snapshot");
    let mut json = serde_json::to_value(state).unwrap();
    let object = json
        .as_object_mut()
        .expect("MarketContextState should serialize to a JSON object");
    object.remove("hierarchy");

    assert!(
        serde_json::from_value::<MarketContext>(json.clone()).is_err(),
        "the v1 shape requires an explicit hierarchy key"
    );
    json["hierarchy"] = serde_json::Value::Null;
    let restored: MarketContext = serde_json::from_value(json).unwrap();
    assert!(restored.get_discount("USD-OIS").is_ok());
    assert!(restored.hierarchy().is_none());
}

#[test]
fn market_context_state_schema_permits_explicit_null_hierarchy() {
    // `hierarchy` must stay in `required` (the v1 shape demands the key) while
    // still admitting `null`, matching the serde behaviour asserted in
    // `market_context_requires_hierarchy_key_and_accepts_explicit_null`.
    let schema = serde_json::to_value(schemars::schema_for!(MarketContextState))
        .expect("MarketContextState schema serializes");

    let required: Vec<&str> = schema["required"]
        .as_array()
        .expect("root schema declares `required`")
        .iter()
        .map(|value| value.as_str().expect("required entries are strings"))
        .collect();
    for key in [
        "published_fixings",
        "overnight_projections",
        "student_t_fits",
        "cap_floor_hw1f_models",
        "swaption_hw1f_models",
        "stochastic_vol_models",
        "fx",
    ] {
        assert!(
            schema["properties"].get(key).is_some(),
            "missing state property {key}"
        );
        assert!(!required.contains(&key), "{key} may be omitted");
    }
    let fixture = serde_json::to_value(semantic_restore_fixture()).expect("market snapshot");
    for key in schema["properties"]
        .as_object()
        .expect("schema properties")
        .keys()
    {
        let mut without_key = fixture.clone();
        without_key.as_object_mut().unwrap().remove(key);
        assert_eq!(
            required.contains(&key.as_str()),
            serde_json::from_value::<MarketContextState>(without_key).is_err(),
            "schema and snapshot loader must agree on whether {key} is required"
        );
    }

    let hierarchy = &schema["properties"]["hierarchy"];
    let branches = hierarchy["anyOf"].as_array().unwrap_or_else(|| {
        panic!("`hierarchy` must be a nullable union, got: {hierarchy}");
    });
    assert!(
        branches.iter().any(|branch| branch["type"] == "null"),
        "`hierarchy` must admit an explicit null branch, got: {hierarchy}"
    );
}

#[test]
fn market_context_missing_schema_version_is_rejected_by_all_loaders() {
    let mut json = serde_json::to_value(
        MarketContextState::try_from(&MarketContext::new()).expect("coherent market snapshot"),
    )
    .expect("state serializes");
    json.as_object_mut()
        .expect("state is object")
        .remove("schema_version");

    serde_json::from_value::<MarketContextState>(json.clone())
        .expect_err("ordinary serde requires schema_version");

    let bytes = serde_json::to_vec(&json).expect("fixture serializes");
    let error = MarketContext::from_state_slice(&bytes, &LoadLimits::default())
        .expect_err("strict loading requires an explicit schema_version");
    let ContractError::Report(report) = error else {
        panic!("expected structured report");
    };
    assert_eq!(report.get_diagnostics()[0].code, "contract/version-missing");
    assert_eq!(
        report.get_diagnostics()[0].pointer.as_deref(),
        Some("/schema_version")
    );
}

#[test]
fn market_context_strict_loader_reports_zero_future_and_malformed_json() {
    for version in [0, finstack_quant_core::wire::SchemaVersion::VALUE + 1] {
        let mut json = serde_json::to_value(
            MarketContextState::try_from(&MarketContext::new()).expect("coherent market snapshot"),
        )
        .expect("state serializes");
        json.as_object_mut()
            .expect("state is object")
            .insert("schema_version".into(), serde_json::json!(version));
        let bytes = serde_json::to_vec(&json).expect("fixture serializes");
        let error = MarketContext::from_state_slice(&bytes, &LoadLimits::default())
            .expect_err("unsupported version must fail");
        let ContractError::Report(report) = error else {
            panic!("expected structured report");
        };
        assert_eq!(
            report.get_diagnostics()[0].code,
            "contract/version-unsupported"
        );
        assert_eq!(report.get_diagnostics()[0].actual_version, Some(version));
    }

    let error = MarketContext::from_state_slice(b"{", &LoadLimits::default())
        .expect_err("malformed JSON must fail");
    let ContractError::Report(report) = error else {
        panic!("expected structured report");
    };
    assert_eq!(report.get_diagnostics()[0].code, "contract/parse-error");
}

#[test]
fn market_context_state_rejects_unsupported_versions() {
    for version in [0, finstack_quant_core::wire::SchemaVersion::VALUE + 1] {
        let mut json = serde_json::to_value(
            MarketContextState::try_from(&MarketContext::new()).expect("coherent market snapshot"),
        )
        .expect("state serializes");
        json.as_object_mut()
            .expect("state is object")
            .insert("schema_version".into(), serde_json::json!(version));

        let restored: Result<MarketContextState, _> = serde_json::from_value(json);
        assert!(
            restored.is_err(),
            "MarketContextState serde should reject version {version}"
        );
    }
}

#[test]
fn market_context_state_rejects_unknown_top_level_fields() {
    let mut json = serde_json::to_value(
        MarketContextState::try_from(&MarketContext::new()).expect("coherent market snapshot"),
    )
    .expect("state");
    json.as_object_mut()
        .expect("state is object")
        .insert("unexpected".into(), serde_json::json!(true));

    let result: Result<MarketContextState, _> = serde_json::from_value(json);
    assert!(result.is_err());
}

fn semantic_restore_fixture() -> MarketContextState {
    use finstack_quant_core::market_data::context::{
        CapFloorHullWhiteKey, CapFloorHullWhiteModel, CapFloorHullWhiteVolatility,
        CreditIndexState, CurveState, StudentTFit,
    };

    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(test_date())
        .knots([(0.0, 1.0), (1.0, 0.97)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let hazard = HazardCurve::builder("CDX-HAZARD")
        .base_date(test_date())
        .knots([(1.0, 0.01), (5.0, 0.02)])
        .recovery_rate(0.40)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .expect("hazard curve");
    let base_correlation = BaseCorrelationCurve::builder("CDX-CORRELATION")
        .knots([(3.0, 0.25), (7.0, 0.4)])
        .build()
        .expect("base correlation curve");
    let surface = {
        use finstack_quant_core::market_data::surfaces::{
            VolInterpolationMode, VolQuoteType, VolSurfaceAxis,
        };
        VolSurface::builder("EQ-VOL")
            .expiries(&[1.0])
            .secondary_values(&[100.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.2])
            .build()
            .expect("vol surface")
    };
    let series = ScalarTimeSeries::new(
        "SERIES",
        vec![(test_date(), 1.0)],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("time series");
    let inflation_index = InflationIndex::new(
        "US-CPI",
        vec![
            finstack_quant_core::market_data::scalars::InflationObservation {
                reference_month: Date::from_calendar_date(2025, Month::January, 1).unwrap(),
                value: 300.0,
                available_on: Date::from_calendar_date(2025, Month::February, 12).unwrap(),
            },
        ],
        super::test_helpers::sample_cpi_series(),
        Date::from_calendar_date(2025, Month::February, 15).unwrap(),
    )
    .expect("inflation index");
    let dividends = DividendSchedule::new(
        "EQ-DIVIDENDS",
        "EQ",
        "EQ",
        Currency::USD,
        vec![
            DividendEvent::new(
                "distribution-1",
                test_date(),
                test_date(),
                Money::new(1.0, Currency::USD).expect("valid money fixture"),
            )
            .unwrap(),
        ],
    )
    .expect("valid dividend schedule");
    let fx_delta_vol = {
        use finstack_quant_core::market_data::surfaces::FxDeltaVolSurface;
        use finstack_quant_core::money::fx::CurrencyPair;
        FxDeltaVolSurface::from_params(
            finstack_quant_core::market_data::surfaces::FxDeltaVolSurfaceParams {
                id: "EURUSD-DELTA-VOL".into(),
                pair: CurrencyPair::new(Currency::EUR, Currency::USD).expect("valid currency pair"),
                expiries: vec![1.0],
                atm_vols: vec![0.08],
                rr_25d: vec![0.01],
                bf_25d: vec![0.005],
                rr_10d: None,
                bf_10d: None,
                expiry_clock: None,
            },
        )
        .expect("FX delta vol surface")
    };
    let vol_cube = VolCube::from_grid(
        "USD-SWAPTION",
        &[1.0],
        &[5.0],
        &[SabrParameterData::new(0.035, 0.5, 0.4, -0.2, None).expect("SABR parameters")],
        &[0.03],
    )
    .expect("vol cube");

    MarketContextState {
        fixing_cutoff: None,
        fixings_known_through: None,
        published_fixings: Default::default(),
        schema_version: finstack_quant_core::wire::SchemaVersion::CURRENT,
        curves: vec![
            CurveState::Discount(discount),
            CurveState::Hazard(hazard),
            CurveState::BaseCorrelation(base_correlation),
        ],
        fx: None,
        surfaces: vec![surface],
        prices: std::collections::BTreeMap::new(),
        series: vec![series],
        inflation_indices: vec![inflation_index],
        dividends: vec![dividends],
        credit_indices: vec![CreditIndexState {
            id: "CDX".into(),
            composition:
                finstack_quant_core::market_data::context::CreditCompositionState::Homogeneous {
                    num_constituents: 125,
                    recovery_rate: 0.4,
                },
            index_credit_curve_id: "CDX-HAZARD".into(),
            correlation_bindings: Vec::new(),
            base_correlation_curve_id: "CDX-CORRELATION".into(),
        }],
        fx_delta_vol_surfaces: vec![fx_delta_vol],
        overnight_projections: Default::default(),
        student_t_fits: vec![StudentTFit {
            id: "CDX-S42-3-7".into(),
            quote_id: "CDX-S42-3-7-5Y".into(),
            index_id: "CDX".into(),
            // Canonical c2 digest of ["CDX", c2(["CDX-HAZARD", 125, null])].
            exposure_fingerprint:
                "sha256:8d0b93d2122756a07c07b435630dee3c04474d8a2c9a6da8151b2d468c859c74".into(),
            series: 42,
            index_version: 1,
            maturity: Date::from_calendar_date(2030, Month::June, 20).unwrap(),
            attachment: 0.03,
            detachment: 0.07,
            discount_curve_id: "USD-OIS".into(),
            base_date: test_date(),
            degrees_of_freedom: 7.0,
            correlation: 0.25,
        }],
        cap_floor_hw1f_models: vec![CapFloorHullWhiteModel {
            key: CapFloorHullWhiteKey {
                discount_curve_id: "USD-OIS".into(),
                forward_curve_id: "USD-TERM-3M".into(),
                index_id: "USD-TERM-3M".into(),
            },
            base_date: test_date(),
            kappa: 0.05,
            volatility: CapFloorHullWhiteVolatility::Scalar(0.01),
        }],
        swaption_hw1f_models: vec![
            finstack_quant_core::market_data::context::SwaptionHullWhiteModel {
                curve_id: "USD-OIS".into(),
                base_date: test_date(),
                day_count: finstack_quant_core::dates::DayCount::Act365F,
                kappa: 0.05,
                sigma: 0.01,
            },
        ],
        stochastic_vol_models: vec![
            finstack_quant_core::market_data::context::StochasticVolModel {
                underlying: "SPX".into(),
                base_date: test_date(),
                day_count: finstack_quant_core::dates::DayCount::Act365F,
                parameters:
                    finstack_quant_core::market_data::context::StochasticVolParameters::Heston {
                        v0: 0.04,
                        kappa: 1.5,
                        theta: 0.04,
                        vol_of_vol: 0.3,
                        rho: -0.7,
                    },
            },
        ],
        vol_cubes: vec![vol_cube],
        hierarchy: None,
    }
}

fn restore_report(state: &MarketContextState) -> finstack_quant_core::contract::FailedReport {
    let bytes = serde_json::to_vec(state).expect("state serializes");
    let error = MarketContext::from_state_slice(&bytes, &LoadLimits::default())
        .expect_err("semantic restore failures must be reported");
    let ContractError::Report(report) = error else {
        panic!("expected a structured report, got {error}");
    };
    report
}

#[test]
fn market_context_restore_detects_duplicates_in_every_vector_state_field() {
    for field in [
        "curves",
        "surfaces",
        "series",
        "inflation_indices",
        "dividends",
        "credit_indices",
        "fx_delta_vol_surfaces",
        "vol_cubes",
        "student_t_fits",
        "cap_floor_hw1f_models",
        "swaption_hw1f_models",
        "stochastic_vol_models",
    ] {
        let mut value = serde_json::to_value(semantic_restore_fixture()).expect("state value");
        let entries = value[field].as_array_mut().expect("vector state field");
        let duplicate_index = entries.len();
        entries.push(entries[0].clone());
        let state: MarketContextState = serde_json::from_value(value).expect("state");

        let report = restore_report(&state);
        assert!(!report.truncated(), "{field}: {report:?}");
        assert_eq!(report.get_diagnostics().len(), 1, "{field}: {report:?}");
        let diagnostic = &report.get_diagnostics()[0];
        assert_eq!(diagnostic.code, "market-context/duplicate-id", "{field}");
        assert_eq!(
            diagnostic.pointer.as_deref(),
            Some(format!("/{field}/{duplicate_index}").as_str()),
            "{field}"
        );
    }
}

#[test]
fn market_context_restores_complete_calibrated_models_and_analytic_discounting() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::context::CurveState;
    use finstack_quant_core::market_data::term_structures::{
        NelsonSiegelModel, OvernightProjection, ParametricCurve,
    };

    let mut state = semantic_restore_fixture();
    state
        .published_fixings
        .insert("USD-SOFR".into(), test_date());
    state.overnight_projections.insert(
        "USD-OIS".into(),
        OvernightProjection {
            index_id: "USD-SOFR".into(),
            projection_curve_id: "USD-SOFR-PROJECTION".into(),
        },
    );
    let ns = ParametricCurve::builder("EUR-NS")
        .base_date(test_date())
        .day_count(DayCount::Act365F)
        .model(NelsonSiegelModel::ns(0.03, 0.0, 0.0, 2.0).unwrap())
        .build()
        .unwrap();
    state.curves.push(CurveState::Parametric(ns));
    let bytes = serde_json::to_vec(&state).unwrap();
    let (market, _) = MarketContext::from_state_slice(&bytes, &LoadLimits::default()).unwrap();
    assert!(market.get_fixing_published("USD-SOFR", test_date()));
    assert!(market.get_forward("USD-SOFR-PROJECTION").is_ok());
    let model = &state.cap_floor_hw1f_models[0];
    assert_eq!(market.get_cap_floor_hw1f(&model.key).unwrap(), model);
    let fit = &state.student_t_fits[0];
    assert_eq!(market.get_student_t_fit(&fit.id).unwrap(), fit);
    let discount = market.get_discounting("EUR-NS").unwrap();
    assert!((discount.df(2.5).unwrap() - 0.9277434863285529).abs() < 1e-14);
    assert!(market.get_discounting("CDX-HAZARD").is_err());
    let roundtrip = MarketContextState::try_from(&market).unwrap();
    assert_eq!(roundtrip.published_fixings, state.published_fixings);
    assert_eq!(roundtrip.overnight_projections, state.overnight_projections);
    assert_eq!(roundtrip.cap_floor_hw1f_models, state.cap_floor_hw1f_models);
    assert_eq!(roundtrip.student_t_fits, state.student_t_fits);
}

#[test]
fn fitted_student_t_rejects_distinct_fractional_strikes_that_share_a_percent_knot() {
    let mut state = semantic_restore_fixture();
    let mut market = MarketContext::try_from(state.clone()).unwrap();
    let fit = &mut state.student_t_fits[0];
    fit.detachment = fit.attachment.next_up();
    assert!(market.insert_student_t_fit_mut(fit.clone()).is_err());
    let bytes = serde_json::to_vec(&state).expect("state JSON");
    assert!(MarketContext::from_state_slice(&bytes, &LoadLimits::default()).is_err());
}

#[test]
fn student_t_fit_rejects_pool_replacement_and_stale_restoration() {
    use finstack_quant_core::market_data::context::CreditCompositionState;

    let mut state = semantic_restore_fixture();
    let mut market = MarketContext::try_from(state.clone()).unwrap();
    let mut selection = state.credit_indices[0].clone();
    selection.composition = CreditCompositionState::Homogeneous {
        num_constituents: 100,
        recovery_rate: 0.4,
    };
    let mismatch = market.insert_credit_index_state(&selection).unwrap_err();
    assert!(mismatch.to_string().contains("original credit pool"));
    assert_eq!(
        market.get_credit_index("CDX").unwrap().num_constituents(),
        125
    );
    market.clear_student_t_fits_mut();
    market.insert_credit_index_state(&selection).unwrap();
    let fit = state.student_t_fits[0].clone();
    let mismatch = market.insert_student_t_fit_mut(fit).unwrap_err();
    assert!(mismatch.to_string().contains("original credit pool"));
    state.credit_indices[0] = selection;
    assert!(MarketContext::try_from(state).is_err());
}

#[test]
fn student_t_fit_insertion_and_state_restore_enforce_the_same_df_domain() {
    let mut state = semantic_restore_fixture();
    let mut market = MarketContext::try_from(state.clone()).unwrap();
    for (df, supported) in [
        (2.0, false),
        (2.0_f64.next_up(), true),
        (1e8, true),
        (1e8_f64.next_up(), false),
    ] {
        state.student_t_fits[0].degrees_of_freedom = df;
        assert_eq!(
            market
                .insert_student_t_fit_mut(state.student_t_fits[0].clone())
                .is_ok(),
            supported,
            "insertion at {df}"
        );
        let bytes = serde_json::to_vec(&state).expect("state JSON");
        assert_eq!(
            MarketContext::from_state_slice(&bytes, &LoadLimits::default()).is_ok(),
            supported,
            "restoration at {df}"
        );
    }
}

#[test]
fn market_context_restore_reports_every_credit_index_reference_without_truncation() {
    let mut state = semantic_restore_fixture();
    let credit_index = &mut state.credit_indices[0];
    credit_index.index_credit_curve_id = "MISSING-HAZARD".into();
    credit_index.base_correlation_curve_id = "MISSING-CORRELATION".into();
    credit_index.composition =
        finstack_quant_core::market_data::context::CreditCompositionState::Named {
            members: vec![
                finstack_quant_core::market_data::context::CreditMemberState {
                    issuer_id: "ISSUER/A".into(),
                    credit_curve_id: "MISSING-ISSUER-HAZARD".into(),
                    recovery_rate: 0.4,
                    weight: 1.0,
                },
            ],
        };

    let report = restore_report(&state);
    assert!(!report.truncated());
    assert_eq!(report.get_diagnostics().len(), 3, "{report:?}");
    assert!(
        report.get_diagnostics().iter().all(|diagnostic| {
            diagnostic.code == "market-context/missing-credit-index-reference"
        })
    );
    let pointers: std::collections::BTreeSet<&str> = report
        .get_diagnostics()
        .iter()
        .filter_map(|diagnostic| diagnostic.pointer.as_deref())
        .collect();
    assert_eq!(
        pointers,
        std::collections::BTreeSet::from([
            "/credit_indices/0/base_correlation_curve_id",
            "/credit_indices/0/index_credit_curve_id",
            "/credit_indices/0/composition/members/0/credit_curve_id",
        ])
    );
}

#[test]
fn market_context_restore_uses_quote_only_fx_snapshot() {
    let fx_provider = Arc::new(SimpleFxProvider::new());
    let fx = FxMatrix::with_config(fx_provider, FxConfig::new(Some(Currency::USD)))
        .expect("valid FxConfig");
    fx.set_quotes(&[(Currency::USD, Currency::EUR, 1.10)])
        .expect("valid test quote");
    fx.set_quotes(&[(Currency::USD, Currency::GBP, 0.80)])
        .expect("valid test quote");

    let ctx = MarketContext::new().insert_fx(fx);
    let restored: MarketContext =
        serde_json::from_str(&serde_json::to_string(&ctx).unwrap()).unwrap();
    let restored_fx = restored.fx().expect("restored snapshot should contain FX");

    let direct = restored_fx
        .rate(FxQuery::new(
            Currency::USD,
            Currency::EUR,
            test_date(),
            finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
        ))
        .expect("captured direct quote should restore");
    assert!((direct.rate - 1.10).abs() < 1e-12);

    let reciprocal = restored_fx
        .rate(FxQuery::new(
            Currency::EUR,
            Currency::USD,
            test_date(),
            finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
        ))
        .expect("reciprocal of captured quote should restore");
    assert!((reciprocal.rate - 0.9090909090909091).abs() < 1e-12);

    let triangulated = restored_fx
        .rate(FxQuery::new(
            Currency::EUR,
            Currency::GBP,
            test_date(),
            finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate,
        ))
        .expect("restored snapshot should triangulate from captured quotes");
    assert!((triangulated.rate - 0.7272727272727273).abs() < 1e-12);
}

#[test]
fn market_context_state_is_deterministically_sorted_and_roundtrips_full_snapshot() {
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::money::Money;

    let d = test_date();

    // Intentionally insert in "unsorted" order to verify deterministic state ordering.
    let discount_b = DiscountCurve::builder("B-DISC")
        .base_date(d)
        .knots([(0.0, 1.0), (5.0, 0.9)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let discount_a = DiscountCurve::builder("A-DISC")
        .base_date(d)
        .knots([(0.0, 1.0), (5.0, 0.92)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let hazard = HazardCurve::builder("CDX-HAZ")
        .base_date(d)
        .knots([(1.0, 0.01), (5.0, 0.02)])
        .recovery_rate(0.40)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .unwrap();
    let base_corr = BaseCorrelationCurve::builder("CDX-BC")
        .knots([(3.0, 0.25), (7.0, 0.4)])
        .build()
        .unwrap();

    use finstack_quant_core::market_data::term_structures::CreditMember;
    let issuer2_haz = HazardCurve::builder("ISSUER2-HAZ")
        .base_date(d)
        .knots([(1.0, 0.02), (5.0, 0.03)])
        .recovery_rate(0.40)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .unwrap();
    let credit_index = CreditIndexData::builder()
        .index_credit_curve(std::sync::Arc::new(hazard.clone()))
        .base_correlation_curve(std::sync::Arc::new(base_corr.clone()))
        .named([
            (
                "ISSUER1".into(),
                CreditMember {
                    curve: std::sync::Arc::new(hazard.clone()),
                    recovery_rate: 0.35,
                    weight: 0.6,
                },
            ),
            (
                "ISSUER2".into(),
                CreditMember {
                    curve: std::sync::Arc::new(issuer2_haz.clone()),
                    recovery_rate: 0.4,
                    weight: 0.4,
                },
            ),
        ])
        .build()
        .unwrap();

    let series = ScalarTimeSeries::new(
        "TS",
        vec![(d, 1.0)],
        None,
        SeriesInterpolation::Linear,
        SeriesExtrapolation::Error,
    )
    .unwrap();

    let surface = {
        use finstack_quant_core::market_data::surfaces::{
            VolInterpolationMode, VolQuoteType, VolSurfaceAxis,
        };
        VolSurface::builder("VOL")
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

    let ctx = MarketContext::new()
        .insert(discount_b)
        .expect("insert market curve")
        .insert(discount_a)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve")
        .insert(issuer2_haz)
        .expect("insert market curve")
        .insert(base_corr)
        .expect("insert market curve")
        .insert_credit_index("CDX", credit_index)
        .expect("canonical credit index")
        .insert_series(series)
        .insert_surface(surface)
        .insert_price(
            "EQ-SPOT",
            MarketScalar::price(Money::new(100.0, Currency::USD).expect("valid money fixture")),
        );

    let state = MarketContextState::try_from(&ctx).expect("coherent market snapshot");

    // Restore the same rich index directly after all referenced curves are loaded.
    let mut without_indices = state.clone();
    without_indices.credit_indices.clear();
    let mut direct = MarketContext::try_from(without_indices).expect("curve-only context");
    let credit_state = &state.credit_indices[0];
    direct
        .insert_credit_index_state(credit_state)
        .expect("restore index");
    assert_eq!(
        serde_json::to_value(MarketContextState::try_from(&direct).expect("direct snapshot"))
            .unwrap(),
        serde_json::to_value(&state).unwrap(),
    );
    let original = direct.get_credit_index("CDX").unwrap();
    for invalid in 0..8 {
        let mut bad = credit_state.clone();
        let finstack_quant_core::market_data::context::CreditCompositionState::Named { members } =
            &mut bad.composition
        else {
            unreachable!()
        };
        match invalid {
            0 => bad.index_credit_curve_id = "MISSING".into(),
            1 => bad.base_correlation_curve_id = "MISSING".into(),
            2 => members[0].credit_curve_id = "MISSING".into(),
            3 => members[0].recovery_rate = f64::NAN,
            4 => members.clear(),
            5 => members[0].weight = 0.9,
            6 => members[0].issuer_id = "ISSUER2".into(),
            _ => members[0].issuer_id = " ".into(),
        }
        assert!(
            direct.insert_credit_index_state(&bad).is_err(),
            "case {invalid}"
        );
        assert!(std::sync::Arc::ptr_eq(
            &original,
            &direct.get_credit_index("CDX").unwrap()
        ));
    }

    // Curves are sorted by id in the state representation.
    let ids: Vec<String> = state
        .curves
        .iter()
        .map(|c| match c {
            finstack_quant_core::market_data::context::CurveState::Discount(day_count) => {
                day_count.id().to_string()
            }
            finstack_quant_core::market_data::context::CurveState::Forward(fc) => {
                fc.id().to_string()
            }
            finstack_quant_core::market_data::context::CurveState::Hazard(hc) => {
                hc.id().to_string()
            }
            finstack_quant_core::market_data::context::CurveState::Inflation(ic) => {
                ic.id().to_string()
            }
            finstack_quant_core::market_data::context::CurveState::BaseCorrelation(bc) => {
                bc.id().to_string()
            }
            finstack_quant_core::market_data::context::CurveState::Price(pc) => pc.id().to_string(),
            finstack_quant_core::market_data::context::CurveState::Parametric(pc) => {
                pc.id().to_string()
            }
        })
        .collect();
    assert_eq!(
        ids,
        vec!["A-DISC", "B-DISC", "CDX-BC", "CDX-HAZ", "ISSUER2-HAZ"]
    );

    // Full JSON roundtrip should preserve ability to resolve referenced curves
    let json = serde_json::to_string_pretty(&ctx).unwrap();
    let roundtripped: MarketContext = serde_json::from_str(&json).unwrap();

    assert!(roundtripped.get_discount("A-DISC").is_ok());
    assert!(roundtripped.get_discount("B-DISC").is_ok());
    assert!(roundtripped.get_hazard("CDX-HAZ").is_ok());
    assert!(roundtripped.get_base_correlation("CDX-BC").is_ok());
    assert!(roundtripped.get_credit_index("CDX").is_ok());
    assert!(roundtripped.get_series("TS").is_ok());
    assert!(roundtripped.get_surface("VOL").is_ok());
    assert!(roundtripped.get_price("EQ-SPOT").is_ok());
}

#[test]
fn curve_storage_roundtrip_and_market_context_state_error_branch() {
    use finstack_quant_core::market_data::context::CurveState;

    // Also exercise CurveState serde directly
    let st = CurveState::Discount(
        DiscountCurve::builder("X")
            .base_date(test_date())
            .knots([(0.0, 1.0), (1.0, 0.99)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap(),
    );
    let json = serde_json::to_string(&st).unwrap();
    let _back: CurveState = serde_json::from_str(&json).unwrap();

    // MarketContextState -> MarketContext error branch: credit index references missing curve IDs.
    let bad_state = MarketContextState {
        fixing_cutoff: None,
        fixings_known_through: None,
        published_fixings: Default::default(),
        schema_version: finstack_quant_core::wire::SchemaVersion::CURRENT,
        curves: vec![],
        fx: None,
        surfaces: vec![],
        prices: std::collections::BTreeMap::new(),
        series: vec![],
        inflation_indices: vec![],
        dividends: vec![],
        credit_indices: vec![
            finstack_quant_core::market_data::context::CreditIndexState {
                id: "CDX".to_string(),
                composition:
                    finstack_quant_core::market_data::context::CreditCompositionState::Homogeneous {
                        num_constituents: 125,
                        recovery_rate: 0.4,
                    },
                index_credit_curve_id: "MISSING-HAZ".to_string(),
                correlation_bindings: Vec::new(),
                base_correlation_curve_id: "MISSING-BC".to_string(),
            },
        ],
        fx_delta_vol_surfaces: vec![],
        overnight_projections: Default::default(),
        student_t_fits: Vec::new(),
        cap_floor_hw1f_models: Vec::new(),
        swaption_hw1f_models: Vec::new(),
        stochastic_vol_models: Vec::new(),
        vol_cubes: vec![],
        hierarchy: None,
    };
    assert!(MarketContext::try_from(bad_state).is_err());
}

#[test]
fn curve_state_and_storage_roundtrip_all_variants() {
    use finstack_quant_core::market_data::context::CurveState;
    use finstack_quant_core::market_data::term_structures::{
        BaseCorrelationCurve, DiscountCurve, ForwardCurve, HazardCurve, InflationCurve,
    };

    let d = test_date();

    let disc = DiscountCurve::builder("DISC")
        .base_date(d)
        .knots([(0.0, 1.0), (1.0, 0.99)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let fwd = ForwardCurve::builder("FWD")
        .base_date(d)
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .knots([(0.0, 1.0), (1.0, 0.97)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let haz = HazardCurve::builder("HAZ")
        .base_date(d)
        .knots([(1.0, 0.01), (5.0, 0.02)])
        .recovery_rate(0.40)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .unwrap();
    let inf = InflationCurve::builder("INF")
        .series(super::test_helpers::sample_cpi_series())
        .base_date(d)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([(0.0, 100.0), (1.0, 101.0)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .build()
        .unwrap();
    let bc = BaseCorrelationCurve::builder("BC")
        .knots([(3.0, 0.25), (7.0, 0.4)])
        .build()
        .unwrap();

    let states = vec![
        CurveState::Discount(disc),
        CurveState::Forward(fwd),
        CurveState::Hazard(haz),
        CurveState::Inflation(inf),
        CurveState::BaseCorrelation(bc),
    ];
    for st in states {
        let json = serde_json::to_string(&st).unwrap();
        let _back: CurveState = serde_json::from_str(&json).unwrap();
    }
}

#[test]
fn market_context_state_roundtrip_hits_more_state_serde_lines() {
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::term_structures::{
        BaseCorrelationCurve, CreditIndexData, DiscountCurve, ForwardCurve, HazardCurve,
        InflationCurve,
    };
    use finstack_quant_core::money::Money;
    use std::sync::Arc;

    let d = test_date();

    // Curves of all variants (exercise CurveState enum coverage)
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(d)
        .knots([(0.0, 1.0), (5.0, 0.9)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let fwd = ForwardCurve::builder("USD-SOFR")
        .base_date(d)
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .knots([(0.0, 1.0), (5.0, 0.84)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let haz = HazardCurve::builder("CDX-HAZ")
        .base_date(d)
        .knots([(1.0, 0.01), (5.0, 0.02)])
        .recovery_rate(0.40)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .unwrap();
    let issuer_haz = HazardCurve::builder("ISSUER-HAZ")
        .base_date(d)
        .knots([(1.0, 0.02), (5.0, 0.03)])
        .recovery_rate(0.40)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .unwrap();
    let inf = InflationCurve::builder("US-CPI-CURVE")
        .series(super::test_helpers::sample_cpi_series())
        .base_date(d)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([(0.0, 100.0), (1.0, 101.0)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .build()
        .unwrap();
    let bc = BaseCorrelationCurve::builder("CDX-BC")
        .knots([(3.0, 0.25), (7.0, 0.4)])
        .build()
        .unwrap();

    let mut issuer_curves = finstack_quant_core::FxHashMap::default();
    issuer_curves.insert("ISSUER".to_string(), Arc::new(issuer_haz.clone()));

    let credit_index = CreditIndexData::builder()
        .index_credit_curve(Arc::new(haz.clone()))
        .base_correlation_curve(Arc::new(bc.clone()))
        .equal_weighted(issuer_curves, 0.4)
        .build()
        .unwrap();

    // Inflation index (separate from inflation curve)
    let idx = InflationIndex::new(
        "US-CPI",
        vec![
            finstack_quant_core::market_data::scalars::InflationObservation {
                reference_month: Date::from_calendar_date(d.year(), d.month(), 1).unwrap(),
                value: 300.0,
                available_on: d.add_months(1).unwrap(),
            },
        ],
        super::test_helpers::sample_cpi_series(),
        d.add_months(2).unwrap(),
    )
    .unwrap();

    let series = ScalarTimeSeries::new(
        "TS",
        vec![(d, 1.0)],
        None,
        SeriesInterpolation::Linear,
        SeriesExtrapolation::Error,
    )
    .unwrap();

    let surface = {
        use finstack_quant_core::market_data::surfaces::{
            VolInterpolationMode, VolQuoteType, VolSurfaceAxis,
        };
        VolSurface::builder("VOL")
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

    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve")
        .insert(haz)
        .expect("insert market curve")
        .insert(issuer_haz)
        .expect("insert market curve")
        .insert(inf)
        .expect("insert market curve")
        .insert(bc)
        .expect("insert market curve")
        .insert_credit_index("CDX", credit_index)
        .expect("canonical credit index")
        .insert_inflation_index(idx)
        .insert_series(series)
        .insert_surface(surface)
        .insert_price(
            "EQ-SPOT",
            MarketScalar::price(Money::new(100.0, Currency::USD).expect("valid money fixture")),
        );

    // Roundtrip via MarketContextState explicitly
    let state = MarketContextState::try_from(&ctx).expect("coherent market snapshot");
    let json = serde_json::to_string(&state).unwrap();
    let back_state: MarketContextState = serde_json::from_str(&json).unwrap();
    let rebuilt = MarketContext::try_from(back_state).unwrap();

    assert!(rebuilt.get_discount("USD-OIS").is_ok());
    assert!(rebuilt.get_forward("USD-SOFR").is_ok());
    assert!(rebuilt.get_hazard("CDX-HAZ").is_ok());
    assert!(rebuilt.get_hazard("ISSUER-HAZ").is_ok());
    assert!(rebuilt.get_inflation_curve("US-CPI-CURVE").is_ok());
    assert!(rebuilt.get_base_correlation("CDX-BC").is_ok());
    assert!(rebuilt.get_credit_index("CDX").is_ok());
    assert!(rebuilt.get_inflation_index("US-CPI").is_ok());
    assert!(rebuilt.get_series("TS").is_ok());
    assert!(rebuilt.get_surface("VOL").is_ok());
    assert!(rebuilt.get_price("EQ-SPOT").is_ok());
}

// Strict serde: unknown fields rejected on inbound curve/surface states

/// Asserts `value` round-trips through JSON and that adding one unknown
/// top-level field makes deserialization fail (deny_unknown_fields works).
fn assert_strict_inbound<T>(value: &T)
where
    T: serde::Serialize + serde::de::DeserializeOwned,
{
    let json = serde_json::to_value(value).unwrap();

    // Original valid JSON still deserializes (wire format unchanged).
    let _: T = serde_json::from_value(json.clone()).unwrap();

    // Unknown top-level field is rejected.
    let mut tampered = json;
    tampered
        .as_object_mut()
        .expect("serialized state should be a JSON object")
        .insert("typo_field".to_string(), serde_json::json!(1));
    assert!(
        serde_json::from_value::<T>(tampered).is_err(),
        "unknown top-level field should be rejected"
    );
}

#[test]
fn discount_curve_rejects_unknown_fields() {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(test_date())
        .knots([(0.0, 1.0), (5.0, 0.9)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    assert_strict_inbound(&curve);
}

#[test]
fn forward_curve_rejects_unknown_fields() {
    let curve = ForwardCurve::builder("USD-SOFR")
        .base_date(test_date())
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .knots([(0.0, 1.0), (5.0, 0.84)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    assert_strict_inbound(&curve);
}

#[test]
fn hazard_curve_rejects_unknown_fields() {
    let curve = HazardCurve::builder("CDX-HAZ")
        .base_date(test_date())
        .knots([(1.0, 0.01), (5.0, 0.02)])
        .recovery_rate(0.40)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .unwrap();
    assert_strict_inbound(&curve);
}

#[test]
fn inflation_curve_rejects_unknown_fields() {
    use finstack_quant_core::market_data::term_structures::InflationCurve;
    let curve = InflationCurve::builder("US-CPI-CURVE")
        .series(super::test_helpers::sample_cpi_series())
        .base_date(test_date())
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([(0.0, 100.0), (1.0, 101.0)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .build()
        .unwrap();
    assert_strict_inbound(&curve);
}

#[test]
fn price_curve_rejects_unknown_fields() {
    use finstack_quant_core::market_data::term_structures::PriceCurve;
    let curve = PriceCurve::builder("WTI")
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .base_date(test_date())
        .knots([(0.0, 70.0), (1.0, 72.0)])
        .build()
        .unwrap();
    assert_strict_inbound(&curve);
}

#[test]
fn volatility_index_curve_rejects_unknown_fields() {
    use finstack_quant_core::market_data::term_structures::{PriceCurve, PriceCurveKind};
    let curve = PriceCurve::builder("VIX")
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .kind(PriceCurveKind::VolIndex)
        .base_date(test_date())
        .knots([(0.0, 15.0), (1.0, 18.0)])
        .build()
        .unwrap();
    assert_strict_inbound(&curve);
}

#[test]
fn volatility_index_kind_is_carried_by_price_curve_snapshot() {
    use finstack_quant_core::market_data::context::{
        CurveState, MarketContext, MarketContextState,
    };
    use finstack_quant_core::market_data::term_structures::{PriceCurve, PriceCurveKind};

    let curve = PriceCurve::builder("VIX")
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .kind(PriceCurveKind::VolIndex)
        .base_date(test_date())
        .knots([(0.0, 15.0), (1.0, 18.0)])
        .build()
        .unwrap();
    let context = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");
    assert_eq!(
        context.get_vol_index_curve("VIX").unwrap().kind(),
        PriceCurveKind::VolIndex
    );
    let error = context.get_price_curve("VIX").unwrap_err().to_string();
    assert!(
        error.contains("Price") && error.contains("VolIndex"),
        "wrong-kind lookup names both curve types: {error}"
    );
    assert_eq!(context.stats().curve_counts.get("VolIndex"), Some(&1));
    assert_eq!(context.stats().curve_counts.get("Price"), None);

    let state = MarketContextState::try_from(&context).unwrap();
    assert!(matches!(
        &state.curves[0],
        CurveState::Price(curve) if curve.kind() == PriceCurveKind::VolIndex
    ));
    let wire = serde_json::to_value(state).unwrap();
    assert_eq!(wire["curves"][0]["type"], "price");
    assert_eq!(wire["curves"][0]["level_kind"], "vol_index");
}

#[test]
fn forward_variance_curve_rejects_unknown_fields() {
    use finstack_quant_core::market_data::term_structures::ForwardVarianceCurve;
    let curve = ForwardVarianceCurve::from_points(&[(0.0, 0.04), (1.0, 0.05)]).unwrap();
    assert_strict_inbound(&curve);
}

#[test]
fn forward_variance_curve_rejects_invalid_values_on_deserialize() {
    use finstack_quant_core::market_data::term_structures::ForwardVarianceCurve;
    // Structurally valid but semantically invalid: non-positive variance.
    let json = serde_json::json!({ "interpolation": "linear", "times": [0.0, 1.0], "values": [0.04, -0.05] });
    assert!(serde_json::from_value::<ForwardVarianceCurve>(json).is_err());
    // Mismatched lengths are also rejected.
    let json =
        serde_json::json!({ "interpolation": "linear", "times": [0.0, 1.0], "values": [0.04] });
    assert!(serde_json::from_value::<ForwardVarianceCurve>(json).is_err());
}

fn sample_fx_delta_surface() -> finstack_quant_core::market_data::surfaces::FxDeltaVolSurface {
    use finstack_quant_core::market_data::surfaces::FxDeltaVolSurface;
    use finstack_quant_core::money::fx::CurrencyPair;
    FxDeltaVolSurface::from_params(
        finstack_quant_core::market_data::surfaces::FxDeltaVolSurfaceParams {
            id: "EURUSD-DELTA-VOL".into(),
            pair: CurrencyPair::new(Currency::EUR, Currency::USD).unwrap(),
            expiries: vec![0.25, 0.5, 1.0],
            atm_vols: vec![0.08, 0.085, 0.09],
            rr_25d: vec![0.01, 0.012, 0.015],
            bf_25d: vec![0.005, 0.006, 0.007],
            rr_10d: None,
            bf_10d: None,
            expiry_clock: None,
        },
    )
    .unwrap()
}

#[test]
fn fx_delta_vol_surface_rejects_unknown_fields() {
    let surface = sample_fx_delta_surface();
    assert_strict_inbound(&surface);
}

#[test]
fn fx_delta_vol_surface_rejects_invalid_data_on_deserialize() {
    use finstack_quant_core::market_data::surfaces::FxDeltaVolSurface;
    let surface = sample_fx_delta_surface();
    let mut json = serde_json::to_value(&surface).unwrap();
    // Structurally valid but semantically invalid: non-monotonic expiries.
    json.as_object_mut()
        .unwrap()
        .insert("expiries".to_string(), serde_json::json!([1.0, 0.5, 2.0]));
    assert!(serde_json::from_value::<FxDeltaVolSurface>(json).is_err());
}

#[test]
fn fx_delta_vol_surface_requires_paired_wings_on_deserialize() {
    use finstack_quant_core::market_data::surfaces::FxDeltaVolSurface;
    use finstack_quant_core::money::fx::CurrencyPair;
    let surface = FxDeltaVolSurface::from_params(
        finstack_quant_core::market_data::surfaces::FxDeltaVolSurfaceParams {
            id: "EURUSD".into(),
            pair: CurrencyPair::new(Currency::EUR, Currency::USD).unwrap(),
            expiries: vec![1.0],
            atm_vols: vec![0.1],
            rr_25d: vec![0.01],
            bf_25d: vec![0.005],
            rr_10d: Some(vec![0.02]),
            bf_10d: Some(vec![0.01]),
            expiry_clock: None,
        },
    )
    .unwrap();
    let json = serde_json::to_value(&surface).unwrap();
    assert!(serde_json::from_value::<FxDeltaVolSurface>(json.clone()).is_ok());
    for field in ["rr_10d", "bf_10d"] {
        let mut missing = json.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<FxDeltaVolSurface>(missing).is_err());
        let mut null = json.clone();
        null[field] = serde_json::Value::Null;
        assert!(serde_json::from_value::<FxDeltaVolSurface>(null).is_err());
    }
}

#[test]
fn fx_delta_vol_surface_constructor_owns_wing_pairing() {
    use finstack_quant_core::market_data::surfaces::{FxDeltaVolSurface, FxDeltaVolSurfaceParams};
    use finstack_quant_core::money::fx::CurrencyPair;
    use finstack_quant_core::types::CurveId;
    let build = |rr: Option<Vec<f64>>, bf: Option<Vec<f64>>| {
        FxDeltaVolSurface::from_params(FxDeltaVolSurfaceParams {
            id: CurveId::new("EURUSD"),
            pair: CurrencyPair::new(Currency::EUR, Currency::USD).unwrap(),
            expiries: vec![1.0],
            atm_vols: vec![0.1],
            rr_25d: vec![0.01],
            bf_25d: vec![0.005],
            rr_10d: rr,
            bf_10d: bf,
            expiry_clock: None,
        })
    };
    for (rr, bf) in [(Some(vec![0.02]), None), (None, Some(vec![0.01]))] {
        let err = build(rr, bf).expect_err("unpaired 10-delta wings");
        assert_eq!(
            err,
            finstack_quant_core::Error::Validation(
                "rr_10d and bf_10d must both be provided or both omitted".into()
            )
        );
    }
    assert!(build(None, None).expect("no wings").rr_10d().is_none());
}

#[test]
fn fx_delta_vol_surface_requires_pair_and_roundtrips_clock() {
    use finstack_quant_core::dates::{DayCount, DayCountContextState, VolatilityClock};
    use finstack_quant_core::market_data::surfaces::FxDeltaVolSurface;
    use finstack_quant_core::money::fx::CurrencyPair;

    let surface = sample_fx_delta_surface();
    let json = serde_json::to_value(&surface).unwrap();
    let mut missing = json.clone();
    missing.as_object_mut().unwrap().remove("pair");
    assert!(
        serde_json::from_value::<FxDeltaVolSurface>(missing).is_err(),
        "missing required field pair must fail"
    );
    // The quote profile is fixed (forward-unadjusted delta, DNS ATM, smile
    // butterfly); convention fields are not part of the wire form.
    for field in ["delta_convention", "atm_convention", "butterfly_convention"] {
        let mut extra = json.clone();
        extra[field] = serde_json::json!("forward_unadjusted");
        assert!(
            serde_json::from_value::<FxDeltaVolSurface>(extra).is_err(),
            "unknown field {field} must be rejected"
        );
    }

    let mut bad_pair = json;
    bad_pair["pair"] = serde_json::json!({"base": "EUR", "quote": "EUR"});
    assert!(serde_json::from_value::<FxDeltaVolSurface>(bad_pair).is_err());

    let clock = VolatilityClock::new(
        test_date(),
        DayCount::Act365F,
        DayCountContextState::default(),
    )
    .unwrap();
    let with_clock = FxDeltaVolSurface::from_params(
        finstack_quant_core::market_data::surfaces::FxDeltaVolSurfaceParams {
            id: "EURUSD-CLOCK".into(),
            pair: CurrencyPair::new(Currency::EUR, Currency::USD).unwrap(),
            expiries: vec![1.0],
            atm_vols: vec![0.09],
            rr_25d: vec![0.01],
            bf_25d: vec![0.005],
            rr_10d: None,
            bf_10d: None,
            expiry_clock: Some(clock.clone()),
        },
    )
    .unwrap();
    let encoded = serde_json::to_value(&with_clock).unwrap();
    let decoded: FxDeltaVolSurface = serde_json::from_value(encoded).unwrap();
    assert_eq!(decoded.expiry_clock(), Some(&clock));
}

#[test]
fn model_param_blocks_validate_on_direct_deserialization() {
    use finstack_quant_core::market_data::context::{StochasticVolModel, SwaptionHullWhiteModel};

    for invalid_hw1f in [
        serde_json::json!({
            "curve_id": "   ",
            "base_date": "2025-01-01",
            "day_count": "act_365f",
            "kappa": 0.03,
            "sigma": 0.01
        }),
        serde_json::json!({
            "curve_id": "USD-OIS",
            "base_date": "2025-01-01",
            "day_count": "act_365f",
            "kappa": -0.01,
            "sigma": 0.01
        }),
        serde_json::json!({
            "curve_id": "USD-OIS",
            "base_date": "2025-01-01",
            "day_count": "act_365f",
            "kappa": 0.03,
            "sigma": -0.01
        }),
    ] {
        assert!(
            serde_json::from_value::<SwaptionHullWhiteModel>(invalid_hw1f.clone()).is_err(),
            "expected direct deserialization rejection for {invalid_hw1f}"
        );
    }

    for invalid_sv in [
        serde_json::json!({
            "underlying": "",
            "base_date": "2025-01-01",
            "day_count": "act_365f",
            "parameters": {
                "type": "heston",
                "v0": 0.04,
                "kappa": 1.0,
                "theta": 0.04,
                "vol_of_vol": 0.2,
                "rho": -0.5
            }
        }),
        serde_json::json!({
            "underlying": "SPX",
            "base_date": "2025-01-01",
            "day_count": "act_365f",
            "parameters": {
                "type": "heston",
                "v0": 0.04,
                "kappa": 0.0,
                "theta": 0.04,
                "vol_of_vol": 0.2,
                "rho": -0.5
            }
        }),
        serde_json::json!({
            "underlying": "SPX",
            "base_date": "2025-01-01",
            "day_count": "act_365f",
            "parameters": {
                "type": "rough_heston",
                "v0": 0.04,
                "kappa": 1.0,
                "theta": 0.04,
                "vol_of_vol": 0.2,
                "rho": 1.0,
                "hurst": 0.1
            }
        }),
        serde_json::json!({
            "underlying": "SPX",
            "base_date": "2025-01-01",
            "day_count": "act_365f",
            "parameters": {
                "type": "rough_bergomi",
                "eta": 1.5,
                "hurst": 0.5,
                "rho": -0.5
            }
        }),
    ] {
        assert!(
            serde_json::from_value::<StochasticVolModel>(invalid_sv.clone()).is_err(),
            "expected direct deserialization rejection for {invalid_sv}"
        );
    }

    // Valid deterministic zero limits remain accepted on direct deserialization.
    let zero_hw1f = serde_json::from_value::<SwaptionHullWhiteModel>(serde_json::json!({
        "curve_id": "USD-OIS",
        "base_date": "2025-01-01",
        "day_count": "act_365f",
        "kappa": 0.0,
        "sigma": 0.0
    }))
    .expect("zero HW1F limits must deserialize");
    assert_eq!(zero_hw1f.kappa, 0.0);
    assert_eq!(zero_hw1f.sigma, 0.0);
}
