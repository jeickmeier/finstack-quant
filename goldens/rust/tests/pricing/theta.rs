//! Theta runs at 1D, 1M and 6M for every pricing fixture, one family per source.
//!
//! Theta holds the market fixed and rolls the valuation date, so the rolled
//! repricing crosses every index fixing inside the horizon. Every base price
//! must succeed. Every roll must be finite or return the specified diagnostic
//! for an unsupported state. No external value is compared here. The same sweep
//! covers the regression pins and registry examples in the valuations crate.
//!
//! The QuantLib sweeps exceed the fast suite's 60-second budget and run nightly.
//!
//! Set `THETA_SURVEY_OUT=<prefix>` to write each family and horizon survey as
//! `<prefix>.<family>.<horizon>`, one tab-separated line per run.

use finstack_quant_calibration::recalibration::pricing_options;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
};
use finstack_quant_goldens::pricing::resolve_market;
use finstack_quant_goldens::schema::GoldenFixture;
use finstack_quant_goldens::walk::{fixture_paths, relative_path};
use finstack_quant_valuations::pricer::{parse_boxed_instrument_from_json, price_instrument};
use serde_json::{Map, Value, json};
use std::path::PathBuf;

/// Theta horizon as `(label, count, unit)` of `theta_period`.
type Horizon = (&'static str, u32, &'static str);

const HORIZONS: [Horizon; 3] = [("1D", 1, "days"), ("1M", 1, "months"), ("6M", 6, "months")];

/// `(fixture, horizon, diagnostic substring)` for a known theta limitation.
/// A different error or a successful roll fails the test.
///
/// Bond futures are physically delivered; horizons reaching `delivery_start`
/// are intentionally rejected in favor of the typed delivery result.
const EXPECTED_FAILURES: &[(&str, &str, &str)] = &[(
    "pricing/quantlib/bond_future/ust_10y_bond_future_quantlib.json",
    "6M",
    "theta horizon reaches physical delivery",
)];

struct Case {
    name: String,
    instrument: String,
    market: MarketContext,
    as_of: String,
    model: String,
}

fn cases(source: &str) -> Vec<Case> {
    fixture_paths(&format!("pricing/{source}"))
        .expect("pricing fixtures")
        .into_iter()
        .map(|path| {
            let raw = std::fs::read_to_string(&path).expect("read fixture");
            let fixture: GoldenFixture = serde_json::from_str(&raw).expect("parse fixture");
            let pricing = fixture.pricing().expect("pricing body");
            let name = relative_path(&path).expect("fixture under goldens/data");
            let mut market =
                resolve_market(&pricing.market).unwrap_or_else(|e| panic!("{name}: market: {e}"));
            // Quote snapshots supply the opening price inputs. The theta
            // survey separately configures its hypothetical roll destinations.
            // Never replace actual history or alter the vendor dataset.
            for (series, currency) in [
                ("FIXING:USD-SOFR", Currency::USD),
                ("FIXING:USD-SOFR-3M", Currency::USD),
                ("FIXING:USD-3M-CME-TERM-SOFR", Currency::USD),
                ("FIXING:USD-TERM-1M", Currency::USD),
                ("FIXING:USD-TERM-3M", Currency::USD),
                ("FIXING:USD-CMS-10Y", Currency::USD),
                ("FIXING:EUR-EURIBOR-3M", Currency::EUR),
                ("FIXING:EUR-TERM-3M", Currency::EUR),
            ] {
                if !market.series_iter().any(|(id, _)| id.as_str() == series) {
                    market.insert_series_mut(
                        ScalarTimeSeries::new(
                            series,
                            vec![],
                            Some(currency),
                            SeriesInterpolation::Step,
                            SeriesExtrapolation::Error,
                        )
                        .expect("theta survey destination"),
                    );
                }
            }
            Case {
                market,
                instrument: pricing.instrument.to_string(),
                as_of: fixture.metadata.valuation_date.clone(),
                model: pricing.model.clone(),
                name,
            }
        })
        .collect()
}

fn price(
    case: &Case,
    metrics: &[String],
    overrides: Option<&Map<String, Value>>,
) -> Result<Option<f64>, String> {
    let instrument = parse_boxed_instrument_from_json(&case.instrument, overrides, None)
        .map_err(|e| format!("parse: {e}"))?;
    let result = price_instrument(
        &instrument,
        &case.market,
        &case.as_of,
        &case.model,
        metrics,
        pricing_options(),
    )
    .map_err(|e| e.to_string())?;
    Ok(result.get_measures().get("theta").copied())
}

/// One finite theta, or the error of the roll. A failure of the base price is
/// reported as such, so it cannot satisfy an expected theta error. The base is
/// priced only after a failure, which spares every passing fixture a valuation.
fn theta(case: &Case, (_, count, unit): Horizon) -> Result<f64, String> {
    let overrides = json!({"theta_period": {"count": count, "unit": unit}});
    match price(case, &["theta".to_string()], overrides.as_object()) {
        Ok(Some(value)) if value.is_finite() => Ok(value),
        Ok(Some(value)) => Err(format!("non-finite theta {value}")),
        Ok(None) => Err("theta missing from result".to_string()),
        Err(error) => match price(case, &[], None) {
            Ok(_) => Err(error),
            Err(base) => Err(format!("{BASE_ERROR}: {base}")),
        },
    }
}

const BASE_ERROR: &str = "base valuation failed";

fn check(source: &str, horizons: &[Horizon]) {
    let cases = cases(source);
    let mut unexpected = Vec::new();
    for &horizon in horizons {
        let label = horizon.0;
        let mut report = Vec::new();
        for case in &cases {
            let name = &case.name;
            let expected = EXPECTED_FAILURES
                .iter()
                .find(|(fixture, at, _)| fixture == name && *at == label)
                .map(|(_, _, reason)| *reason);
            match theta(case, horizon) {
                Ok(value) => {
                    report.push(format!("{name}\t{label}\tok\t{value}\n"));
                    if expected.is_some() {
                        unexpected.push(format!("{name} {label}: stale expected failure"));
                    }
                }
                Err(error) => {
                    report.push(format!("{name}\t{label}\terror\t{error}\n"));
                    if error.starts_with(BASE_ERROR)
                        || expected.is_none_or(|reason| !error.contains(reason))
                    {
                        unexpected.push(format!("{name} {label}: {error}"));
                    }
                }
            }
        }
        if let Ok(prefix) = std::env::var("THETA_SURVEY_OUT") {
            std::fs::write(format!("{prefix}.{source}.{label}"), report.concat())
                .expect("write theta survey");
        }
    }
    assert!(
        unexpected.is_empty(),
        "{} unexpected theta outcomes:\n{}",
        unexpected.len(),
        unexpected.join("\n")
    );
}

/// The families are a partition of every fixture under `pricing/`: a new
/// source directory must be added to a family here, not silently skipped.
#[test]
fn golden_families_cover_every_pricing_fixture() {
    let mut families: Vec<PathBuf> = ["bloomberg", "quantlib", "published"]
        .iter()
        .flat_map(|source| fixture_paths(&format!("pricing/{source}")).expect("pricing fixtures"))
        .collect();
    families.sort();
    assert_eq!(
        families,
        fixture_paths("pricing").expect("pricing fixtures"),
        "theta families must cover every pricing fixture exactly once"
    );
}

#[test]
fn theta_is_finite_bloomberg_goldens() {
    check("bloomberg", &HORIZONS);
}

#[test]
fn theta_is_finite_published_goldens() {
    check("published", &HORIZONS);
}

#[test]
#[ignore = "slow: QuantLib theta sweeps exceed the 60s CI budget; covered by mise run rust-test --slow"]
fn theta_is_finite_1d_quantlib_goldens() {
    check("quantlib", &HORIZONS[..1]);
}

#[test]
#[ignore = "slow: QuantLib theta sweeps exceed the 60s CI budget; covered by mise run rust-test --slow"]
fn theta_is_finite_1m_quantlib_goldens() {
    check("quantlib", &HORIZONS[1..2]);
}

#[test]
#[ignore = "slow: QuantLib theta sweeps exceed the 60s CI budget; covered by mise run rust-test --slow"]
fn theta_is_finite_6m_quantlib_goldens() {
    check("quantlib", &HORIZONS[2..]);
}
