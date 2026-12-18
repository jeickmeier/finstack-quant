//! Frozen public-API numerical records for the CCM-I1 ownership investigation.
//!
//! All 30 cases check fixed numerical, Decimal and error controls in the
//! ordinary suite. The optional exporter runs the same checks. Set
//! CCM_CORE_REFERENCE_FILE for an additional exact comparison of complete
//! records and CCM_CORE_EXPORT_DIR to retain an immutable export.

#[path = "context_bump_controls.rs"]
mod controls;
use controls::{BUMPED_SERIES, DISCOUNT_1BP, SURVIVALS, VOL_ABS, VOL_PCT};

#[path = "context_bump_inputs.rs"]
mod inputs;
use inputs::{DISCOUNT_KNOTS, SERIES, VOLS};

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::bumps::{
    BumpMode, BumpSpec, BumpType, BumpUnits, MarketBump,
};
use finstack_quant_core::market_data::context::{MarketContext, MarketContextState};
use finstack_quant_core::market_data::scalars::{
    MarketScalar, ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_core::market_data::surfaces::VolSurface;
use finstack_quant_core::market_data::term_structures::{
    BaseCorrelationCurve, CreditIndexData, DiscountCurve, HazardCurve,
};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_core::{Error, InputError};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::io::Write;
use std::sync::Arc;
use time::{Duration, Month};

const EXPIRIES: [f64; 3] = [0.25, 1.0, 2.0];
const STRIKES: [f64; 3] = [80.0, 100.0, 120.0];

fn base_date() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).expect("fixture date")
}

fn bits(value: f64) -> String {
    format!("{:016x}", value.to_bits())
}

fn sha256(bytes: &[u8]) -> String {
    let mut encoded = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        write!(&mut encoded, "{byte:02x}").expect("format SHA-256 byte");
    }
    encoded
}

fn encode_float_bits(value: &mut Value) {
    match value {
        Value::Number(number) if number.is_f64() => {
            *value = Value::String(bits(number.as_f64().expect("stored f64")));
        }
        Value::Array(values) => values.iter_mut().for_each(encode_float_bits),
        Value::Object(values) => values.values_mut().for_each(encode_float_bits),
        _ => {}
    }
}

fn snapshot(market: &MarketContext) -> Value {
    // MarketContextState sorts every domain identifier and uses BTreeMaps for
    // prices and issuer metadata. Float JSON values are converted before any
    // serialization so no u64 float bit pattern is emitted as a JSON number.
    let state = MarketContextState::try_from(market).expect("coherent state");
    let mut credit_bundles = json!(
        state
            .credit_indices
            .iter()
            .map(|entry| {
                let index = market
                    .get_credit_index(&entry.id)
                    .expect("captured credit index");
                json!({
                    "id": entry.id.as_str(),
                    "index_credit_curve": index.index_credit_curve(),
                    "base_correlation_curve": index.base_correlation_curve(),
                    "issuer_credit_curves": index.issuer_credit_curves(),
                })
            })
            .collect::<Vec<_>>()
    );
    encode_float_bits(&mut credit_bundles);
    let mut state = serde_json::to_value(state).expect("state serialization");
    encode_float_bits(&mut state);
    let mut prices: Vec<_> = market.prices().collect();
    prices.sort_by(|a, b| a.0.cmp(b.0));
    let exact_prices: Vec<_> = prices
        .into_iter()
        .map(|(id, value)| {
            if let Some(value) = value.get_unitless() {
                json!({"id": id.as_str(), "kind": "unitless", "bits": bits(value)})
            } else {
                let value = value.get_price().expect("price scalar");
                json!({
                    "id": id.as_str(), "kind": "money", "currency": value.currency().to_string(),
                    "mantissa": value.amount_decimal().mantissa().to_string(),
                    "scale": value.amount_decimal().scale(),
                })
            }
        })
        .collect();
    json!({"state": state, "exact_prices": exact_prices, "credit_bundles": credit_bundles})
}

fn discount_curve(id: &str) -> DiscountCurve {
    DiscountCurve::builder(id)
        .base_date(base_date())
        .knots(DISCOUNT_KNOTS)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount fixture")
}

fn surface(id: &str) -> VolSurface {
    use finstack_quant_core::market_data::surfaces::{
        VolGridOpts, VolInterpolationMode, VolQuoteType, VolSurfaceAxis,
    };
    VolSurface::from_grid(
        id,
        &EXPIRIES,
        &STRIKES,
        &VOLS,
        VolGridOpts {
            secondary_axis: VolSurfaceAxis::Strike,
            quote_type: VolQuoteType::BlackLognormal,
            interpolation_mode: VolInterpolationMode::Vol,
        },
        None,
    )
    .expect("surface fixture")
}

fn series(id: &str) -> ScalarTimeSeries {
    ScalarTimeSeries::new(
        id,
        SERIES
            .into_iter()
            .enumerate()
            .map(|(i, value)| (base_date() + Duration::days(i as i64), value))
            .collect(),
        Some(Currency::USD),
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("series fixture")
}

fn fixture(unrelated_curves: usize) -> MarketContext {
    let mut market = MarketContext::new();
    for index in 0..unrelated_curves {
        market
            .insert_mut(discount_curve(&format!("CURVE_{index}")))
            .expect("insert market curve");
    }
    market.insert_surface_mut(surface("EQ-VOL"));
    market.insert_price_mut(
        "SPX-SPOT",
        MarketScalar::price(Money::from((100_i64, Currency::USD))),
    );
    market.insert_series_mut(series("SPX-CLOSE"));
    market
}

fn additive(value: f64) -> BumpSpec {
    BumpSpec {
        mode: BumpMode::Additive,
        units: BumpUnits::Fraction,
        value,
        bump_type: BumpType::Parallel,
    }
}

fn discount_bump(id: &str, spec: BumpSpec) -> MarketBump {
    MarketBump::DiscountCurve {
        id: CurveId::new(id),
        spec,
    }
}

fn hazard_bump(id: &str, spec: BumpSpec) -> MarketBump {
    MarketBump::HazardCurve {
        id: CurveId::new(id),
        spec,
    }
}

fn base_corr_bump(id: &str, spec: BumpSpec) -> MarketBump {
    MarketBump::BaseCorrelation {
        id: CurveId::new(id),
        spec,
    }
}

fn surface_bump(id: &str, spec: BumpSpec) -> MarketBump {
    MarketBump::VolSurface {
        id: CurveId::new(id),
        spec,
    }
}

fn price_bump(id: &str, spec: BumpSpec) -> MarketBump {
    MarketBump::PriceScalar {
        id: CurveId::new(id),
        spec,
    }
}

fn unitless_bump(id: &str, spec: BumpSpec) -> MarketBump {
    MarketBump::UnitlessScalar {
        id: CurveId::new(id),
        spec,
    }
}

fn series_bump(id: &str, spec: BumpSpec) -> MarketBump {
    MarketBump::Series {
        id: CurveId::new(id),
        spec,
    }
}

fn bump_records(bumps: &[MarketBump]) -> Vec<Value> {
    bumps
        .iter()
        .enumerate()
        .map(|(index, bump)| {
            if let Some((target, spec)) = bump.target_and_spec() {
                json!({
                    "index": index, "kind": target.kind_name(), "id": target.id().as_str(),
                    "mode": format!("{:?}", spec.mode), "units": format!("{:?}", spec.units),
                    "value_bits": bits(spec.value), "bump_type": format!("{:?}", spec.bump_type),
                })
            } else {
                match bump {
                    MarketBump::VolBucketPct {
                        vol_surface_id,
                        expiries,
                        secondary_values,
                        pct,
                    } => json!({
                        "index": index, "kind": "typed_vol_bucket", "id": vol_surface_id.as_str(),
                        "expiries": expiries.as_ref().map(|values| values.iter().map(|v| bits(*v)).collect::<Vec<_>>()),
                        "secondary_values": secondary_values.as_ref().map(|values| values.iter().map(|v| bits(*v)).collect::<Vec<_>>()),
                        "pct_bits": bits(*pct),
                    }),
                    MarketBump::BaseCorrBucketPts {
                        surface_id,
                        detachments,
                        points,
                    } => json!({
                        "index": index, "kind": "typed_base_correlation_bucket", "id": surface_id.as_str(),
                        "detachments": detachments.as_ref().map(|values| values.iter().map(|v| bits(*v)).collect::<Vec<_>>()),
                        "points_bits": bits(*points),
                    }),
                    MarketBump::FxPct { .. } => panic!("unexpected panel FX bump"),
                    _ => panic!("unexpected typed target bump"),
                }
            }
        })
        .collect()
}

fn record(
    case_id: &str,
    base: &MarketContext,
    bumps: Vec<MarketBump>,
    family: &str,
) -> (MarketContext, Value) {
    let before = snapshot(base);
    let bumped = base.bump(bumps.clone()).expect(case_id);
    assert_eq!(snapshot(base), before, "source mutation in {case_id}");
    let output = snapshot(&bumped);
    let stats = base.stats();
    let payload = json!({
        "case_id": case_id, "resolved_family": family, "ordered_bumps": bump_records(&bumps),
        "consumer_route": "public MarketContext::bump; direct core API fixture",
        "reference_kind": "independent explicit operation oracle plus frozen complete C0 numeric and metadata records",
        "base_date": base_date().to_string(), "total_curve_count": stats.total_curves,
        "unrelated_curve_knots": 40,
        "store_counts": {"surfaces": stats.surface_count, "prices": stats.price_count, "series": stats.series_count, "credit_indices": stats.credit_index_count},
        "surface_grid_shape": [3, 3], "series_observation_count": base.get_series("SPX-CLOSE").expect("close fixture").len(),
        "source_unchanged": true,
        "base_sha256": sha256(&serde_json::to_vec(&before).expect("base bytes")),
        "output_sha256": sha256(&serde_json::to_vec(&output).expect("output bytes")),
        "base": before, "output": output,
    });
    (bumped, payload)
}

fn assert_other_content_unchanged(
    base: &MarketContext,
    bumped: &MarketContext,
    family: &str,
    id: &str,
) {
    let mut restored = bumped.clone();
    match family {
        "curve" => {
            restored
                .insert_mut(base.curve(id).expect("original curve").clone())
                .expect("insert market curve");
        }
        "surface" => {
            restored.insert_surface_mut((*base.get_surface(id).expect("original surface")).clone());
        }
        "price" => {
            restored.insert_price_mut(id, base.get_price(id).expect("original price").clone());
        }
        "series" => {
            restored.insert_series_mut(base.get_series(id).expect("original series").clone());
        }
        _ => panic!("unexpected family"),
    }
    assert_eq!(
        snapshot(&restored),
        snapshot(base),
        "unrelated data changed for {family}/{id}"
    );
}

fn assert_float(actual: f64, expected: f64) {
    assert!(actual.is_finite() && expected.is_finite());
    assert!((actual - expected).abs() <= 1e-12, "{actual} != {expected}");
}

fn assert_money(market: &MarketContext, id: &str, amount: &str) {
    let actual = market
        .get_price(id)
        .expect("money scalar")
        .get_price()
        .expect("wrong scalar variant");
    let expected = Money::from_decimal_str(amount, Currency::USD).expect("reference Decimal");
    assert_eq!(actual.currency(), Currency::USD);
    assert_eq!(actual.amount_decimal(), expected.amount_decimal());
}

fn ordinary_records() -> Vec<Value> {
    let mut records = Vec::new();
    for count in [8, 64, 256, 1024] {
        let base = fixture(count);
        let id = format!("context_bump_mixed/money_multiplier/curves_{count}");
        let (bumped, mut payload) = record(
            &id,
            &base,
            vec![price_bump("SPX-SPOT", BumpSpec::multiplier(1.01))],
            "price",
        );
        assert_money(&bumped, "SPX-SPOT", "101");
        assert_other_content_unchanged(&base, &bumped, "price", "SPX-SPOT");
        payload["unrelated_curve_count"] = json!(count);
        payload["role"] = json!(if count == 1024 {
            "large_context_stress_opportunity"
        } else {
            "opportunity"
        });
        records.push(payload);
    }
    let base = fixture(256);
    for (name, bump, expected, role) in [
        (
            "surface_abs",
            surface_bump("EQ-VOL", additive(0.01)),
            VOL_ABS,
            "opportunity",
        ),
        (
            "typed_vol_bucket",
            MarketBump::VolBucketPct {
                vol_surface_id: CurveId::new("EQ-VOL"),
                expiries: None,
                secondary_values: None,
                pct: 5.0,
            },
            VOL_PCT,
            "unchanged_typed_route_control",
        ),
    ] {
        let id = format!("context_bump_mixed/{name}/curves_256");
        let (bumped, mut payload) = record(&id, &base, vec![bump], "surface");
        let after = bumped.get_surface("EQ-VOL").expect("surface");
        assert_eq!(after.expiries(), EXPIRIES);
        assert_eq!(after.secondary_values(), STRIKES);
        assert_eq!(after.vols().len(), expected.len());
        for (&actual, value) in after.vols().iter().zip(expected) {
            assert_eq!(actual.to_bits(), value.to_bits());
        }
        assert_other_content_unchanged(&base, &bumped, "surface", "EQ-VOL");
        payload["role"] = json!(role);
        payload["unrelated_curve_count"] = json!(256);
        records.push(payload);
    }
    let (bumped, mut payload) = record(
        "context_bump_mixed/series_multiplier/curves_256",
        &base,
        vec![series_bump("SPX-CLOSE", BumpSpec::multiplier(1.01))],
        "series",
    );
    let after = bumped.get_series("SPX-CLOSE").expect("series");
    assert_eq!(after.len(), 256);
    assert_eq!(after.currency(), Some(Currency::USD));
    assert_eq!(after.interpolation(), SeriesInterpolation::Step);
    for (index, (date, actual)) in after.observations().into_iter().enumerate() {
        assert_eq!(date, base_date() + Duration::days(index as i64));
        assert_eq!(actual.to_bits(), BUMPED_SERIES[index].to_bits());
    }
    assert_other_content_unchanged(&base, &bumped, "series", "SPX-CLOSE");
    payload["role"] = json!("direct_core_api_opportunity");
    payload["unrelated_curve_count"] = json!(256);
    payload["series_observation_count"] = json!(256);
    records.push(payload);

    let mut base = fixture(8);
    base.insert_price_mut("UNIT", MarketScalar::unitless(100.0).expect("unitless"));
    let (bumped, payload) = record(
        "semantic/unitless_multiplier",
        &base,
        vec![unitless_bump("UNIT", BumpSpec::multiplier(1.01))],
        "price",
    );
    let actual = bumped
        .get_price("UNIT")
        .expect("unitless")
        .get_unitless()
        .expect("wrong variant");
    assert_eq!(actual.to_bits(), 101.0_f64.to_bits());
    assert_other_content_unchanged(&base, &bumped, "price", "UNIT");
    records.push(payload);
    let (bumped, payload) = record(
        "semantic/ordinary_curve_parallel_bp",
        &base,
        vec![discount_bump("CURVE_0", BumpSpec::parallel_bp(1.0))],
        "curve",
    );
    let after = bumped.get_discount("CURVE_0").expect("after");
    assert_eq!(after.knots().len(), DISCOUNT_1BP.len());
    for (time, expected) in DISCOUNT_1BP {
        assert_float(after.df(time).expect("df"), expected);
    }
    assert_other_content_unchanged(&base, &bumped, "curve", "CURVE_0");
    records.push(payload);
    records
}

fn target_resolution_records() -> Vec<Value> {
    let mut records = Vec::new();
    for (name, has_curve, has_surface, has_price, has_series, family, bump) in [
        (
            "all_families",
            true,
            true,
            true,
            true,
            "curve",
            discount_bump("SHARED", BumpSpec::parallel_bp(1.0)),
        ),
        (
            "curve_before_surface",
            true,
            true,
            false,
            false,
            "curve",
            discount_bump("SHARED", BumpSpec::parallel_bp(1.0)),
        ),
        (
            "surface_before_price",
            false,
            true,
            true,
            false,
            "surface",
            surface_bump("SHARED", additive(0.01)),
        ),
        (
            "price_before_series",
            false,
            false,
            true,
            true,
            "price",
            price_bump("SHARED", BumpSpec::multiplier(1.01)),
        ),
    ] {
        let mut base = fixture(8);
        if has_curve {
            base.insert_mut(discount_curve("SHARED"))
                .expect("insert market curve");
        }
        if has_surface {
            base.insert_surface_mut(surface("SHARED"));
        }
        if has_price {
            base.insert_price_mut(
                "SHARED",
                MarketScalar::price(Money::from((100_i64, Currency::USD))),
            );
        }
        if has_series {
            base.insert_series_mut(series("SHARED"));
        }
        let (bumped, payload) = record(
            &format!("semantic/precedence/{name}"),
            &base,
            vec![bump],
            family,
        );
        match family {
            "curve" => assert_float(
                bumped
                    .get_discount("SHARED")
                    .expect("curve")
                    .df(1.0)
                    .expect("df"),
                0.960693365012195,
            ),
            "surface" => {
                for (&actual, expected) in bumped
                    .get_surface("SHARED")
                    .expect("surface")
                    .vols()
                    .iter()
                    .zip(VOL_ABS)
                {
                    assert_eq!(actual.to_bits(), expected.to_bits());
                }
            }
            "price" => assert_money(&bumped, "SHARED", "101"),
            _ => panic!("unexpected family"),
        }
        assert_other_content_unchanged(&base, &bumped, family, "SHARED");
        records.push(payload);
    }
    records
}

fn ordered_records() -> Vec<Value> {
    let base = fixture(8);
    let add = price_bump("SPX-SPOT", additive(10.0));
    let multiply = price_bump("SPX-SPOT", BumpSpec::multiplier(1.1));
    let mut records = Vec::new();
    for (name, bumps, expected) in [
        (
            "money_add_then_multiply",
            vec![add.clone(), multiply.clone()],
            "121",
        ),
        (
            "money_multiply_then_add",
            vec![multiply.clone(), add.clone()],
            "120",
        ),
    ] {
        let (bumped, payload) = record(&format!("semantic/order/{name}"), &base, bumps, "price");
        assert_money(&bumped, "SPX-SPOT", expected);
        assert_other_content_unchanged(&base, &bumped, "price", "SPX-SPOT");
        records.push(payload);
    }
    let (bumped, payload) = record(
        "semantic/order/interleaved_repeat",
        &base,
        vec![
            add,
            surface_bump("EQ-VOL", additive(0.01)),
            series_bump("SPX-CLOSE", BumpSpec::multiplier(1.01)),
            multiply,
        ],
        "price_surface_series",
    );
    assert_money(&bumped, "SPX-SPOT", "121");
    for (&actual, expected) in bumped
        .get_surface("EQ-VOL")
        .expect("surface")
        .vols()
        .iter()
        .zip(VOL_ABS)
    {
        assert_eq!(actual.to_bits(), expected.to_bits());
    }
    let after = bumped.get_series("SPX-CLOSE").expect("series");
    assert_eq!(after.len(), BUMPED_SERIES.len());
    for (index, (date, actual)) in after.observations().into_iter().enumerate() {
        assert_eq!(date, base_date() + Duration::days(index as i64));
        assert_eq!(actual.to_bits(), BUMPED_SERIES[index].to_bits());
    }
    let mut restored = bumped;
    restored.insert_price_mut(
        "SPX-SPOT",
        base.get_price("SPX-SPOT").expect("original").clone(),
    );
    restored.insert_surface_mut((*base.get_surface("EQ-VOL").expect("original")).clone());
    restored.insert_series_mut(base.get_series("SPX-CLOSE").expect("original").clone());
    assert_eq!(snapshot(&restored), snapshot(&base));
    records.push(payload);
    let (bumped, payload) = record("semantic/empty_bumps", &base, Vec::new(), "none");
    assert_eq!(snapshot(&bumped), snapshot(&base));
    records.push(payload);
    records
}

fn error_record(
    case_id: &str,
    base: &MarketContext,
    bumps: Vec<MarketBump>,
    expected: &str,
) -> Value {
    let before = snapshot(base);
    let error = base.bump(bumps.clone()).expect_err(case_id);
    let (variant, target) = match &error {
        Error::Input(InputError::NotFound { id }) => ("Input::NotFound", Some(id.as_str())),
        Error::Input(InputError::UnsupportedBump { .. }) => ("Input::UnsupportedBump", None),
        Error::Input(InputError::ConversionOverflow) => ("Input::ConversionOverflow", None),
        Error::Validation(_) => ("Validation", None),
        _ => panic!("unfrozen public error variant: {error:?}"),
    };
    assert_eq!(variant, expected, "{case_id}: {error}");
    assert_eq!(snapshot(base), before, "failed bump mutated source");
    json!({
        "case_id": case_id, "role": "required_error_control", "ordered_bumps": bump_records(&bumps),
        "error_variant": variant, "error_target": target, "error_message": error.to_string(),
        "source_unchanged": true, "base": before,
    })
}

fn error_records() -> Vec<Value> {
    let base = fixture(8);
    let mut records = Vec::new();
    for (first, second) in [("ZZ-MISSING", "AA-MISSING"), ("AA-MISSING", "ZZ-MISSING")] {
        let payload = error_record(
            &format!("semantic/errors/first_missing_{first}"),
            &base,
            vec![
                price_bump("SPX-SPOT", BumpSpec::multiplier(1.01)),
                discount_bump(first, additive(0.01)),
                discount_bump(second, additive(0.01)),
            ],
            "Input::NotFound",
        );
        assert_eq!(payload["error_target"], json!(first));
        records.push(payload);
    }
    for (name, value) in [
        ("nan", f64::NAN),
        ("positive_infinity", f64::INFINITY),
        ("negative_infinity", f64::NEG_INFINITY),
    ] {
        records.push(error_record(
            &format!("semantic/errors/{name}"),
            &base,
            vec![price_bump("SPX-SPOT", BumpSpec::multiplier(value))],
            "Validation",
        ));
    }
    let mut collision = base.clone();
    collision.insert_series_mut(series("SPX-SPOT"));
    records.push(error_record(
        "semantic/errors/unsupported_price_must_not_fall_through_to_series",
        &collision,
        vec![price_bump("SPX-SPOT", BumpSpec::parallel_bp(1.0))],
        "Input::UnsupportedBump",
    ));
    records.push(error_record(
        "semantic/errors/unsupported_surface_key_rate",
        &base,
        vec![surface_bump(
            "EQ-VOL",
            BumpSpec::triangular_key_rate_bucket_bp(Some(0.25), 1.0, Some(2.0), 1.0),
        )],
        "Input::UnsupportedBump",
    ));
    // Volatility shocks never floor: a bump below zero is rejected atomically.
    records.push(error_record(
        "semantic/errors/negative_surface_vol",
        &base,
        vec![surface_bump("EQ-VOL", additive(-0.3))],
        "Validation",
    ));
    let overflow = base.clone().insert_price(
        "OVERFLOW",
        MarketScalar::unitless(f64::MAX).expect("finite"),
    );
    records.push(error_record(
        "semantic/errors/scalar_overflow",
        &overflow,
        vec![unitless_bump("OVERFLOW", BumpSpec::multiplier(2.0))],
        "Validation",
    ));
    let overflow = base.insert_price(
        "OVERFLOW",
        MarketScalar::price(
            Money::from_decimal_str("10000000000000000000000000000", Currency::USD)
                .expect("large Money"),
        ),
    );
    records.push(error_record(
        "semantic/errors/money_overflow",
        &overflow,
        vec![price_bump("OVERFLOW", BumpSpec::multiplier(10.0))],
        "Input::ConversionOverflow",
    ));
    records
}

fn credit_fixture() -> MarketContext {
    let hazard = HazardCurve::flat("CDX-HZD", base_date(), 0.02, 0.4, DayCount::Act365F)
        .expect("index hazard");
    let issuer = HazardCurve::flat("ISSUER-HZD", base_date(), 0.03, 0.4, DayCount::Act365F)
        .expect("issuer hazard");
    let correlation = BaseCorrelationCurve::builder("CDX-BC")
        .knots([(3.0, 0.2), (7.0, 0.4), (10.0, 0.5)])
        .build()
        .expect("correlation");
    let index = CreditIndexData::builder()
        .num_constituents(1)
        .recovery_rate(0.4)
        .index_credit_curve(Arc::new(hazard.clone()))
        .base_correlation_curve(Arc::new(correlation.clone()))
        .issuer_curves([("Issuer".to_string(), Arc::new(issuer.clone()))])
        .build()
        .expect("credit index");
    fixture(8)
        .insert(hazard)
        .expect("insert market curve")
        .insert(issuer)
        .expect("insert market curve")
        .insert(correlation)
        .expect("insert market curve")
        .insert_credit_index("CDX", index)
        .expect("canonical index")
}

fn credit_records() -> Vec<Value> {
    let base = credit_fixture();
    let mut records = Vec::new();
    let bumps = vec![
        hazard_bump("CDX-HZD", BumpSpec::parallel_bp(6.0)),
        hazard_bump("ISSUER-HZD", BumpSpec::parallel_bp(12.0)),
        base_corr_bump("CDX-BC", additive(0.01)),
        hazard_bump("CDX-HZD", BumpSpec::parallel_bp(3.0)),
    ];
    let (bumped, mut payload) = record(
        "semantic/credit/ordered_dependency_rebind",
        &base,
        bumps,
        "credit_curves",
    );
    let index = bumped.get_credit_index("CDX").expect("rebound index");
    let hazard = bumped.get_hazard("CDX-HZD").expect("canonical hazard");
    let issuer = bumped.get_hazard("ISSUER-HZD").expect("canonical issuer");
    let correlation = bumped
        .get_base_correlation("CDX-BC")
        .expect("canonical correlation");
    assert!(Arc::ptr_eq(index.index_credit_curve(), &hazard));
    assert!(Arc::ptr_eq(index.base_correlation_curve(), &correlation));
    assert!(Arc::ptr_eq(
        index
            .issuer_credit_curves()
            .expect("issuers")
            .get("Issuer")
            .expect("issuer"),
        &issuer
    ));
    let mut observations = Vec::new();
    for (time, hazard_control, issuer_control) in SURVIVALS {
        // Generic RateBp hazard bumps shift intensity directly (bp / 1e4).
        let hazard_rate = hazard.hazard_rate(time).expect("hazard_rate");
        let issuer_rate = issuer.hazard_rate(time).expect("issuer hazard_rate");
        let hazard_sp = hazard.sp(time).expect("hazard sp");
        let issuer_sp = issuer.sp(time).expect("issuer sp");
        let idx_sp = index.index_credit_curve().sp(time).expect("index sp");
        let idx_issuer_sp = index
            .get_issuer_curve("Issuer")
            .expect("known pool member")
            .sp(time)
            .expect("idx issuer sp");
        assert_float(hazard_rate, 0.0209);
        assert_float(issuer_rate, 0.0312);
        assert_float(hazard_sp, hazard_control);
        assert_float(issuer_sp, issuer_control);
        assert_eq!(idx_sp.to_bits(), hazard_sp.to_bits());
        assert_eq!(idx_issuer_sp.to_bits(), issuer_sp.to_bits());
        observations.push(json!({"time_bits": bits(time), "hazard_bits": bits(hazard_rate), "issuer_bits": bits(issuer_rate), "survival_bits": bits(hazard_sp), "issuer_survival_bits": bits(issuer_sp), "bundled_survival_bits": bits(idx_sp), "bundled_issuer_survival_bits": bits(idx_issuer_sp)}));
    }
    for (&actual, expected) in
        correlation
            .correlations()
            .iter()
            .zip([0.21000000000000002_f64, 0.41000000000000003, 0.51])
    {
        assert_eq!(actual.to_bits(), expected.to_bits());
    }
    payload["credit_observations"] = json!(observations);
    payload["credit_canonical_arc_identity"] = json!(true);
    records.push(payload);
    let (bumped, mut payload) = record(
        "semantic/credit/noncurve_preserves_dependencies",
        &base,
        vec![price_bump("SPX-SPOT", BumpSpec::multiplier(1.01))],
        "price",
    );
    assert_money(&bumped, "SPX-SPOT", "101");
    assert!(Arc::ptr_eq(
        &base.get_credit_index("CDX").expect("base index"),
        &bumped.get_credit_index("CDX").expect("same index")
    ));
    assert_other_content_unchanged(&base, &bumped, "price", "SPX-SPOT");
    payload["credit_index_arc_shared"] = json!(true);
    records.push(payload);
    let (bumped, mut payload) = record(
        "semantic/credit/typed_base_correlation_control",
        &base,
        vec![MarketBump::BaseCorrBucketPts {
            surface_id: CurveId::new("CDX-BC"),
            detachments: Some(vec![7.0]),
            points: 0.01,
        }],
        "base_correlation",
    );
    let direct = bumped.get_base_correlation("CDX-BC").expect("correlation");
    let index = bumped.get_credit_index("CDX").expect("rebound index");
    assert!(Arc::ptr_eq(index.base_correlation_curve(), &direct));
    for (&actual, expected) in direct.correlations().iter().zip([0.2_f64, 0.41, 0.5]) {
        assert_float(actual, expected);
    }
    payload["credit_canonical_arc_identity"] = json!(true);
    records.push(payload);
    records
}

fn checked_records() -> Vec<Value> {
    let mut records = ordinary_records();
    records.extend(target_resolution_records());
    records.extend(ordered_records());
    records.extend(error_records());
    records.extend(credit_records());
    assert_eq!(records.len(), 30);
    records
}

#[test]
fn context_bump_numerical_controls() {
    checked_records();
}

#[test]
#[ignore = "CCM numerical export; run explicitly before matched benchmarks"]
fn export_context_bump_reference() {
    let records = checked_records();
    let payload = json!({
        "schema": "finstack_quant.ccm_context_bump_reference/1",
        "float_encoding": "16-digit hexadecimal f64 to_bits strings",
        "comparison_policy": {"ownership_changes": "exact complete records including f64 bits and Decimal mantissa/scale/currency", "independent_reference_absolute_tolerance": 1e-12},
        "diagnostics": {"owning_map_sharing": null, "allocations": null, "copied_bytes": null, "limitation": "Owning maps are private; this public-API panel reports no map-sharing or allocation measurement. Per-object Arc equality only verifies dependency identity."},
        "test_source_sha256": sha256(include_bytes!("context_bump.rs")),
        "input_source_sha256":sha256(include_bytes!("context_bump_inputs.rs")),
        "control_source_sha256":sha256(include_bytes!("context_bump_controls.rs")),
        "benchmark_source_sha256": sha256(include_bytes!("../../benches/context_bump.rs")),
        "records": records,
    });
    if let Some(path) = std::env::var_os("CCM_CORE_REFERENCE_FILE") {
        let reference: Value =
            serde_json::from_slice(&std::fs::read(path).expect("read frozen C0 reference"))
                .expect("C0 JSON");
        assert_eq!(
            payload["records"], reference["records"],
            "ownership candidate differs from frozen C0 numeric/Decimal/error records"
        );
    }
    // Even without an export location the slow suite exercises the full
    // exporter in an isolated temporary directory after checking the controls.
    let temporary = tempfile::tempdir().expect("temporary export");
    let directory = std::env::var_os("CCM_CORE_EXPORT_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| temporary.path().to_owned());
    std::fs::create_dir_all(&directory).expect("create export directory");
    let bytes = serde_json::to_vec_pretty(&payload).expect("reference JSON");
    let mut output = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(directory.join("context-bump-reference.json"))
        .expect("create new immutable reference");
    output.write_all(&bytes).expect("write reference");
}
