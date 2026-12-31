//! Discovery and validation of the pricing fixtures.

use crate::pricing::{metric_base, requested_metrics};
use crate::schema::{Body, GoldenFixture, Market, SCHEMA};
use finstack_quant_calibration::api::schema::CalibrationEnvelope;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_valuations::pricer::{
    STANDARD, parse_boxed_instrument_from_json, parse_model_key,
};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

const MANUAL_SCREENSHOT_SOURCES: &[&str] = &["bloomberg-screen", "intex"];
const VALID_SOURCES: &[&str] = &[
    "quantlib",
    "bloomberg-api",
    "bloomberg-screen",
    "intex",
    "formula",
    "textbook",
];
const COMMON_TOP_LEVEL_KEYS: &[&str] = &["schema", "metadata", "kind", "expected", "tolerances"];
const PRICING_BODY_KEYS: &[&str] = &["model", "metric_models", "market", "instrument"];
const ZERO_RISK_METRICS_REQUIRING_REASON: &[&str] = &[
    "bucketed_dv01",
    "convexity",
    "cs01",
    "delta",
    "duration_mod",
    "dv01",
    "embedded_option_vega",
    "foreign_rho",
    "gamma",
    "inflation01",
    "recovery01",
    "rho",
    "vega",
];

/// Sorted JSON fixtures below a directory, without `screenshots/` folders.
///
/// # Arguments
///
/// * `relative_dir` - Directory below `goldens/data/`, such as
///   `pricing/quantlib`.
///
/// # Errors
///
/// Returns a message naming the directory that could not be read.
pub fn fixture_paths(relative_dir: &str) -> Result<Vec<PathBuf>, String> {
    let mut paths = Vec::new();
    walk_dir(&crate::data_path(relative_dir), &mut paths)?;
    paths.sort();
    Ok(paths)
}

/// Fixture path below `goldens/data/`, as the report and the discrepancy list
/// name it.
///
/// # Arguments
///
/// * `path` - Path returned by [`fixture_paths`] or [`crate::data_path`].
///
/// # Errors
///
/// Returns a message when the path is outside `goldens/data/`.
pub fn relative_path(path: &Path) -> Result<String, String> {
    path.strip_prefix(crate::data_path(""))
        .map(|relative| relative.to_string_lossy().to_string())
        .map_err(|err| format!("fixture path {path:?} is outside goldens/data: {err}"))
}

fn walk_dir(dir: &Path, paths: &mut Vec<PathBuf>) -> Result<(), String> {
    let read_error = |err: std::io::Error| format!("read directory {}: {err}", dir.display());
    for entry in fs::read_dir(dir).map_err(read_error)? {
        let path = entry.map_err(read_error)?.path();
        if path.is_dir() {
            if path.file_name().and_then(|name| name.to_str()) != Some("screenshots") {
                walk_dir(&path, paths)?;
            }
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("json") {
            paths.push(path);
        }
    }
    Ok(())
}

/// Check a fixture's schema, provenance, tolerances, market and instrument.
///
/// # Arguments
///
/// * `path` - Fixture file under `goldens/data/pricing/<source>/`.
///
/// # Errors
///
/// Returns a message naming the first rule the fixture breaks.
pub fn validate_fixture(path: &Path) -> Result<(), String> {
    let raw = fs::read_to_string(path).map_err(|err| format!("read failed: {err}"))?;
    let fixture: GoldenFixture =
        serde_json::from_str(&raw).map_err(|err| format!("parse failed: {err}"))?;

    if fixture.schema != SCHEMA {
        return Err(format!(
            "schema is '{}', expected '{}'",
            fixture.schema, SCHEMA
        ));
    }

    validate_top_level_keys(&raw, &fixture)?;

    if !VALID_SOURCES.contains(&fixture.metadata.source.as_str()) {
        return Err(format!(
            "metadata.source '{}' is not recognized",
            fixture.metadata.source
        ));
    }

    validate_source_directory(path, &fixture)?;

    validate_non_empty("metadata.name", &fixture.metadata.name)?;
    validate_non_empty("metadata.domain", &fixture.metadata.domain)?;
    validate_non_empty("metadata.description", &fixture.metadata.description)?;
    validate_non_empty("metadata.valuation_date", &fixture.metadata.valuation_date)?;
    validate_non_empty("metadata.source_detail", &fixture.metadata.source_detail)?;
    validate_non_empty("metadata.captured_by", &fixture.metadata.captured_by)?;
    validate_non_empty("metadata.captured_on", &fixture.metadata.captured_on)?;
    validate_non_empty(
        "metadata.last_reviewed_by",
        &fixture.metadata.last_reviewed_by,
    )?;
    validate_non_empty(
        "metadata.last_reviewed_on",
        &fixture.metadata.last_reviewed_on,
    )?;

    for metric in fixture.expected.keys() {
        if !fixture.tolerances.contains_key(metric) {
            return Err(format!("expected has '{metric}' but tolerances does not"));
        }
    }

    for (metric, tolerance) in &fixture.tolerances {
        if !fixture.expected.contains_key(metric) {
            return Err(format!("tolerances has '{metric}' but expected does not"));
        }
        if tolerance.abs.is_none() && tolerance.rel.is_none() {
            return Err(format!("tolerance for '{metric}' has neither abs nor rel"));
        }
    }

    validate_zero_risk_metric_reasons(&fixture)?;

    validate_pricing_body(&fixture)?;

    if MANUAL_SCREENSHOT_SOURCES.contains(&fixture.metadata.source.as_str())
        && fixture.metadata.screenshots.is_empty()
    {
        return Err(format!(
            "source '{}' requires at least one screenshot",
            fixture.metadata.source
        ));
    }

    validate_screenshot_paths(path, &fixture)?;

    Ok(())
}

fn validate_source_directory(path: &Path, fixture: &GoldenFixture) -> Result<(), String> {
    let relative = path
        .strip_prefix(crate::data_path("pricing"))
        .map_err(|_| "pricing fixture must live under goldens/data/pricing".to_string())?;
    let actual = relative
        .components()
        .next()
        .and_then(|component| match component {
            Component::Normal(value) => value.to_str(),
            _ => None,
        })
        .ok_or("pricing fixture is missing its source directory")?;
    let expected = match fixture.metadata.source.as_str() {
        "quantlib" => "quantlib",
        "bloomberg-api" | "bloomberg-screen" => "bloomberg",
        "formula" | "textbook" | "intex" => "published",
        source => return Err(format!("metadata.source '{source}' is not recognized")),
    };

    if actual != expected {
        return Err(format!(
            "metadata.source '{}' requires pricing/{expected}/, found pricing/{actual}/",
            fixture.metadata.source
        ));
    }
    Ok(())
}

fn validate_top_level_keys(raw: &str, fixture: &GoldenFixture) -> Result<(), String> {
    let value: serde_json::Value =
        serde_json::from_str(raw).map_err(|err| format!("parse top-level keys: {err}"))?;
    let object = value.as_object().ok_or("fixture must be a JSON object")?;

    let mut allowed = COMMON_TOP_LEVEL_KEYS
        .iter()
        .copied()
        .collect::<BTreeSet<_>>();
    let body_keys: &[&str] = match &fixture.body {
        Body::Pricing(_) => PRICING_BODY_KEYS,
    };
    allowed.extend(body_keys.iter().copied());

    for key in object.keys() {
        if !allowed.contains(key.as_str()) {
            return Err(format!("fixture has unexpected top-level key '{key}'"));
        }
    }
    Ok(())
}

fn validate_pricing_body(fixture: &GoldenFixture) -> Result<(), String> {
    let pricing = fixture.pricing().ok_or("pricing body expected")?;
    validate_non_empty("model", &pricing.model)?;
    for (key, model) in &pricing.metric_models {
        if key == "npv" || !fixture.expected.contains_key(key) {
            return Err(format!(
                "metric_models must select an expected non-NPV metric: '{key}'"
            ));
        }
        parse_model_key(model).map_err(|err| format!("metric_models.{key}: {err}"))?;
    }

    match &pricing.market {
        Market::Snapshot { data } => {
            serde_json::from_value::<MarketContext>(data.clone())
                .map_err(|err| format!("market.data is not a valid MarketContext: {err}"))?;
        }
        Market::Envelope { envelope } => {
            serde_json::from_value::<CalibrationEnvelope>(envelope.clone()).map_err(|err| {
                format!("market.envelope is not a valid CalibrationEnvelope: {err}")
            })?;
        }
    }

    validate_swaption_underlying_tenor(&pricing.instrument)?;
    let instrument_json = serde_json::to_string(&pricing.instrument)
        .map_err(|err| format!("serialize instrument: {err}"))?;
    let instrument = parse_boxed_instrument_from_json(&instrument_json, None, None)
        .map_err(|err| format!("instrument is not a valid instrument: {err}"))?;

    // A metric base is a standard metric, or a custom one the standard
    // registry registers for this instrument type (e.g. an inflation swap's
    // `pv_fixed`).
    let registry = STANDARD.metrics();
    for metric in requested_metrics(fixture.expected.keys()) {
        let instrument_type = instrument.as_instrument().key();
        if registry.is_applicable(&MetricId::custom(metric.as_str()), instrument_type) {
            continue;
        }
        MetricId::parse_strict(&metric)
            .map_err(|err| format!("expected metric base '{metric}': {err}"))?;
    }

    validate_required_pricing_risk_metrics(fixture)
}

fn validate_swaption_underlying_tenor(instrument_json: &serde_json::Value) -> Result<(), String> {
    let instrument = instrument_json.get("instrument").unwrap_or(instrument_json);
    if instrument.get("type").and_then(serde_json::Value::as_str) != Some("swaption") {
        return Ok(());
    }
    let spec = instrument
        .get("spec")
        .and_then(serde_json::Value::as_object)
        .ok_or("swaption instrument.spec must be an object")?;
    let fixed_tenor = leg_tenor_years(spec, "underlying_fixed_leg")?;
    let float_tenor = leg_tenor_years(spec, "underlying_float_leg")?;
    if fixed_tenor != float_tenor {
        return Err(format!(
            "swaption underlying fixed/float leg tenors differ: fixed={fixed_tenor}y, float={float_tenor}y"
        ));
    }
    Ok(())
}

fn leg_tenor_years(
    spec: &serde_json::Map<String, serde_json::Value>,
    leg_key: &str,
) -> Result<i32, String> {
    let leg = spec
        .get(leg_key)
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| format!("swaption {leg_key} must be an object"))?;
    tenor_years(leg, "start", "end")
}

fn tenor_years(
    object: &serde_json::Map<String, serde_json::Value>,
    start_key: &str,
    end_key: &str,
) -> Result<i32, String> {
    let start = object
        .get(start_key)
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| format!("swaption {start_key} must be a date string"))?;
    let end = object
        .get(end_key)
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| format!("swaption {end_key} must be a date string"))?;
    Ok(iso_year(end)? - iso_year(start)?)
}

fn iso_year(date: &str) -> Result<i32, String> {
    date.get(..4)
        .ok_or_else(|| format!("swaption date '{date}' is not YYYY-MM-DD"))?
        .parse::<i32>()
        .map_err(|err| format!("swaption date '{date}' has invalid year: {err}"))
}

fn validate_required_pricing_risk_metrics(fixture: &GoldenFixture) -> Result<(), String> {
    let domain = fixture.metadata.domain.as_str();
    if domain.starts_with("rates.") && !has_expected_metric(fixture, "dv01") {
        return Err("rates pricing fixtures must assert dv01".to_string());
    }

    if domain.starts_with("fixed_income.")
        && !has_expected_metric(fixture, "dv01")
        && !has_expected_metric(fixture, "yield_dv01")
    {
        return Err("fixed-income pricing fixtures must assert dv01 or yield_dv01".to_string());
    }

    if domain.starts_with("credit.") {
        if !has_expected_metric(fixture, "dv01") {
            return Err("credit pricing fixtures must assert dv01".to_string());
        }
        if fixture.metadata.source == "formula" && !has_expected_metric(fixture, "cs01") {
            return Err("formula credit pricing fixtures must assert canonical cs01".to_string());
        }
    }

    Ok(())
}

fn has_expected_metric(fixture: &GoldenFixture, base_metric: &str) -> bool {
    fixture
        .expected
        .keys()
        .any(|metric| metric_base(metric) == base_metric)
}

fn validate_zero_risk_metric_reasons(fixture: &GoldenFixture) -> Result<(), String> {
    for (metric, expected) in &fixture.expected {
        let base_metric = metric_base(metric);
        if expected.abs() <= f64::EPSILON
            && ZERO_RISK_METRICS_REQUIRING_REASON.contains(&base_metric)
            && !has_zero_metric_reason(fixture, metric)
        {
            return Err(format!(
                "zero risk metric '{metric}' requires a tolerances[metric].tolerance_reason"
            ));
        }
    }
    Ok(())
}

fn has_zero_metric_reason(fixture: &GoldenFixture, metric: &str) -> bool {
    fixture
        .tolerances
        .get(metric)
        .and_then(|tolerance| tolerance.tolerance_reason.as_deref())
        .is_some_and(|reason| !reason.trim().is_empty())
}

fn validate_non_empty(field: &str, value: &str) -> Result<(), String> {
    if value.trim().is_empty() {
        return Err(format!("{field} is empty"));
    }
    Ok(())
}

fn validate_screenshot_paths(path: &Path, fixture: &GoldenFixture) -> Result<(), String> {
    let parent = path.parent().ok_or("fixture has no parent dir")?;
    for shot in &fixture.metadata.screenshots {
        let relative = Path::new(&shot.path);
        if relative.is_absolute()
            || relative.components().any(|component| {
                matches!(
                    component,
                    Component::ParentDir | Component::RootDir | Component::Prefix(_)
                )
            })
            || relative.components().next() != Some(Component::Normal("screenshots".as_ref()))
        {
            return Err(format!(
                "screenshot '{}' must be a relative path under screenshots/",
                shot.path
            ));
        }
        match relative.extension().and_then(|ext| ext.to_str()) {
            Some("png" | "jpg" | "jpeg" | "webp") => {}
            _ => {
                return Err(format!(
                    "screenshot '{}' must use an image extension",
                    shot.path
                ));
            }
        }
        let shot_path = parent.join(relative);
        if !shot_path.exists() {
            return Err(format!(
                "screenshot '{}' does not exist (resolved to {:?})",
                shot.path, shot_path
            ));
        }
        if !is_git_tracked(&shot_path) {
            return Err(format!(
                "screenshot '{}' exists but is not tracked by git",
                shot.path
            ));
        }
    }
    Ok(())
}

fn is_git_tracked(path: &Path) -> bool {
    Command::new("git")
        .arg("ls-files")
        .arg("--error-unmatch")
        .arg(path)
        .output()
        .is_ok_and(|output| output.status.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAP_FLOOR_FIXTURE: &str = "pricing/bloomberg/cap_floor/usd_cap_5y_atm_black.json";
    const FLAT_HAZARD_CDS_FIXTURE: &str =
        "pricing/quantlib/cds/cds_quantlib_flat_hazard_decomposition.json";
    const DEPOSIT_FIXTURE: &str = "pricing/quantlib/deposit/usd_deposit_3m.json";
    const SWAPTION_FIXTURE: &str =
        "pricing/quantlib/swaption/usd_black_1y1y_payer_swaption_quantlib.json";

    #[test]
    fn pricing_body_rejects_invalid_metric_models() {
        for (key, model) in [
            ("npv", "discounting"),
            ("typo", "discounting"),
            ("dv01", "typo"),
        ] {
            let mut fixture = load_fixture(DEPOSIT_FIXTURE);
            let Body::Pricing(pricing) = &mut fixture.body;
            pricing
                .metric_models
                .insert(key.to_string(), model.to_string());
            let err = validate_pricing_body(&fixture).expect_err("invalid metric selector");
            assert!(err.contains("metric_models"), "unexpected error: {err}");
        }
    }

    #[test]
    fn pricing_body_rejects_invalid_instrument() {
        let mut fixture = load_fixture(DEPOSIT_FIXTURE);
        let Body::Pricing(pricing) = &mut fixture.body;
        pricing.instrument = serde_json::json!({
            "schema": "finstack_quant.instrument/1",
            "instrument": {"type": "deposit", "spec": {}}
        });

        let err = validate_pricing_body(&fixture)
            .expect_err("invalid instrument must fail pricing walk validation");

        assert!(err.contains("instrument"), "unexpected error: {err}");
    }

    #[test]
    fn pricing_body_rejects_zero_risk_metric_without_reason() {
        let mut fixture = load_fixture(DEPOSIT_FIXTURE);
        fixture.expected.insert("dv01".to_string(), 0.0);
        fixture.tolerances.insert(
            "dv01".to_string(),
            crate::schema::ToleranceEntry {
                abs: Some(1e-9),
                rel: None,
                tolerance_reason: None,
            },
        );

        let err = validate_zero_risk_metric_reasons(&fixture)
            .expect_err("zero dv01 without a reason must fail");

        assert!(err.contains("dv01"), "unexpected error: {err}");
    }

    #[test]
    fn quantlib_credit_pricing_body_accepts_missing_incomparable_cs01() {
        let fixture = load_fixture(FLAT_HAZARD_CDS_FIXTURE);

        validate_pricing_body(&fixture)
            .expect("QuantLib direct-hazard references need not assert incomparable CS01");
    }

    #[test]
    fn formula_credit_pricing_body_requires_canonical_cs01() {
        let mut fixture = load_fixture(FLAT_HAZARD_CDS_FIXTURE);
        fixture.metadata.source = "formula".to_string();

        let err = validate_pricing_body(&fixture)
            .expect_err("formula credit fixtures must assert canonical CS01");

        assert!(err.contains("canonical cs01"), "unexpected error: {err}");
    }

    #[test]
    fn manual_screenshot_paths_must_stay_under_screenshots_directory() {
        let path = crate::data_path(CAP_FLOOR_FIXTURE);
        let mut fixture = load_fixture(CAP_FLOOR_FIXTURE);
        fixture.metadata.screenshots[0].path = "../usd_cap_5y_atm_black.json".to_string();

        let err = validate_screenshot_paths(&path, &fixture)
            .expect_err("manual screenshot evidence must not escape screenshots/");

        assert!(err.contains("screenshots/"), "unexpected error: {err}");
    }

    #[test]
    fn pricing_body_rejects_inconsistent_swaption_leg_tenors() {
        let mut fixture = load_fixture(SWAPTION_FIXTURE);
        let Body::Pricing(pricing) = &mut fixture.body;
        pricing.instrument["instrument"]["spec"]["underlying_fixed_leg"]["end"] =
            serde_json::json!("2031-05-05");
        pricing.instrument["instrument"]["spec"]["underlying_float_leg"]["end"] =
            serde_json::json!("2032-05-05");

        let err = validate_pricing_body(&fixture)
            .expect_err("swaption top-level tenor must agree with underlying leg tenors");

        assert!(err.contains("swaption"), "unexpected error: {err}");
    }

    #[test]
    fn top_level_keys_reject_unknown_field() {
        let path = crate::data_path(DEPOSIT_FIXTURE);
        let raw = fs::read_to_string(&path).expect("read fixture");
        let mut value: serde_json::Value = serde_json::from_str(&raw).expect("parse");
        value["unexpected"] = serde_json::json!(true);
        let raw = serde_json::to_string(&value).expect("serialize");
        let fixture: GoldenFixture = serde_json::from_str(&raw).expect("reparse");

        let err = validate_top_level_keys(&raw, &fixture)
            .expect_err("unknown top-level key must be rejected");

        assert!(err.contains("unexpected"), "unexpected error: {err}");
    }

    fn load_fixture(relative_path: &str) -> GoldenFixture {
        let raw = fs::read_to_string(crate::data_path(relative_path)).expect("read fixture");
        serde_json::from_str(&raw).expect("parse fixture")
    }
}
