//! Every pricing fixture is valid, and none depends on spelling out a default.

use finstack_quant_goldens::schema::GoldenFixture;
use finstack_quant_goldens::walk::{fixture_paths, relative_path, validate_fixture};
use finstack_quant_valuations::pricer::parse_boxed_instrument_from_json;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

#[test]
fn all_fixtures_well_formed() {
    let failures = fixture_paths("pricing")
        .expect("pricing fixtures")
        .iter()
        .filter_map(|path| {
            validate_fixture(path)
                .err()
                .map(|msg| format!("{}: {msg}", path.display()))
        })
        .collect::<Vec<_>>();

    assert!(
        failures.is_empty(),
        "{} fixture(s) failed validation:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn pricing_fixture_discovery_uses_existing_json_files() {
    let relatives = fixture_paths("pricing")
        .expect("pricing fixtures")
        .iter()
        .map(|path| relative_path(path).expect("fixture under goldens/data"))
        .collect::<BTreeSet<_>>();

    assert!(relatives.contains("pricing/bloomberg/cds/cds_5y_par_spread.json"));
    assert!(relatives.contains("pricing/bloomberg/irs/usd_sofr_5y_receive_fixed_swpm.json"));
    assert!(!relatives.contains("pricing/bloomberg/cds/cds_5y_running_upfront.json"));
}

#[test]
fn pricing_instrument_json_accepts_omitted_golden_defaults() {
    let failures = fixture_paths("pricing")
        .expect("pricing fixtures")
        .into_iter()
        .filter_map(|path| {
            let relative = relative_path(&path).expect("fixture under goldens/data");
            stripped_default_instrument_parse_error(&path).map(|err| format!("{relative}: {err}"))
        })
        .collect::<Vec<_>>();

    assert!(
        failures.is_empty(),
        "{} pricing fixture(s) require explicit default instrument inputs:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

fn stripped_default_instrument_parse_error(path: &Path) -> Option<String> {
    let raw = match fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(err) => return Some(format!("read failed: {err}")),
    };
    let fixture: GoldenFixture = match serde_json::from_str(&raw) {
        Ok(fixture) => fixture,
        Err(err) => return Some(format!("parse failed: {err}")),
    };
    let Some(pricing) = fixture.pricing() else {
        return Some("not a pricing fixture".to_string());
    };

    let mut instrument_json = pricing.instrument.clone();
    strip_default_instrument_inputs(&mut instrument_json);
    let instrument_json = match serde_json::to_string(&instrument_json) {
        Ok(instrument_json) => instrument_json,
        Err(err) => return Some(format!("serialize stripped instrument: {err}")),
    };

    parse_boxed_instrument_from_json(&instrument_json, None, None)
        .err()
        .map(|err| format!("stripped default instrument inputs failed to parse: {err}"))
}

fn strip_default_instrument_inputs(value: &mut serde_json::Value) {
    let Some(object) = value.as_object_mut() else {
        return;
    };

    for child in object.values_mut() {
        strip_default_instrument_inputs(child);
    }

    remove_default_string(object, "coupon_type", "cash");
    // Cashflow schedule parameters carry no default convention (006); only
    // instrument-level conventions default to Modified Following.
    let is_schedule_params = ["frequency", "day_count", "calendar_id"]
        .iter()
        .all(|key| object.contains_key(*key));
    if !is_schedule_params {
        remove_default_string(object, "business_day_convention", "modified_following");
    }
    remove_default_string(object, "stub", "short_front");
    remove_default_string(object, "vol_surface_extrapolation", "error");
    remove_default_string(object, "bond_risk_basis", "bullet_discountable");
    remove_default_bool(object, "adaptive_bumps", false);
    remove_default_bool(object, "end_of_month", false);
    remove_default_i64(object, "payment_lag_days", 0);
    remove_default_f64(object, "vol_shift", 0.0);
    remove_empty_array(object, "discrete_dividends");
    remove_empty_object(object, "instrument_pricing_overrides");
    remove_empty_object(object, "metric_pricing_overrides");
    remove_empty_object(object, "scenario_pricing_overrides");
}

fn remove_default_string(
    object: &mut serde_json::Map<String, serde_json::Value>,
    key: &str,
    default: &str,
) {
    if object.get(key).and_then(serde_json::Value::as_str) == Some(default) {
        object.remove(key);
    }
}

fn remove_default_bool(
    object: &mut serde_json::Map<String, serde_json::Value>,
    key: &str,
    default: bool,
) {
    if object.get(key).and_then(serde_json::Value::as_bool) == Some(default) {
        object.remove(key);
    }
}

fn remove_default_i64(
    object: &mut serde_json::Map<String, serde_json::Value>,
    key: &str,
    default: i64,
) {
    if object.get(key).and_then(serde_json::Value::as_i64) == Some(default) {
        object.remove(key);
    }
}

fn remove_default_f64(
    object: &mut serde_json::Map<String, serde_json::Value>,
    key: &str,
    default: f64,
) {
    if object
        .get(key)
        .and_then(serde_json::Value::as_f64)
        .is_some_and(|value| (value - default).abs() < f64::EPSILON)
    {
        object.remove(key);
    }
}

fn remove_empty_array(object: &mut serde_json::Map<String, serde_json::Value>, key: &str) {
    if object
        .get(key)
        .and_then(serde_json::Value::as_array)
        .is_some_and(Vec::is_empty)
    {
        object.remove(key);
    }
}

fn remove_empty_object(object: &mut serde_json::Map<String, serde_json::Value>, key: &str) {
    if object
        .get(key)
        .and_then(serde_json::Value::as_object)
        .is_some_and(serde_json::Map::is_empty)
    {
        object.remove(key);
    }
}
