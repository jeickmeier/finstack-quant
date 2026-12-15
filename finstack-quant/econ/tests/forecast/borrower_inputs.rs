//! Published inputs and rolling-window boundaries for the Juniper borrower.
use finstack_quant_econ::{ForecastRow, ForecastRun, QuarterlyForecastSpec, Release, forecast};

fn fixture(day: &str, targets: &[&str], models: &[&str]) -> QuarterlyForecastSpec {
    let mut spec: QuarterlyForecastSpec =
        serde_json::from_str(include_str!("../../examples/quarterly_borrower.json")).unwrap();
    spec.decisions.retain(|d| d.id == day);
    spec.targets.retain(|t| targets.contains(&t.name.as_str()));
    spec.models = models.iter().map(|s| String::from(*s)).collect();
    spec.combinations.clear();
    spec.scenarios.clear();
    spec.simulation = None;
    spec
}

fn release<'a>(spec: &'a mut QuarterlyForecastSpec, id: &str) -> &'a mut Release {
    spec.releases.iter_mut().find(|r| r.id == id).unwrap()
}

fn row<'a>(run: &'a ForecastRun, target: &str, model: &str) -> &'a ForecastRow {
    run.rows
        .iter()
        .find(|r| r.target == target && r.point.model == model)
        .unwrap()
}

#[test]
fn panel_and_dynamic_fits_never_lag_across_the_window_boundary() {
    let mut spec = fixture(
        "2025-09-30",
        &["cash_interest"],
        &["dynamic", "pooled", "within"],
    );
    spec.decisions[0].horizons = vec![1];
    spec.window = Some(16);
    let reference = forecast(&spec).unwrap();
    assert_eq!(reference.decisions[0].start, 8086);
    assert_eq!(reference.rows.len(), 3);
    assert!(reference.rows.iter().all(|r| r.point.value.is_some()));

    release(&mut spec, "r0.45.60").value *= 2.;
    let outside = forecast(&spec).unwrap();
    assert_eq!(reference.decisions[0].fits, outside.decisions[0].fits);
    assert_eq!(reference.rows, outside.rows);

    release(&mut spec, "r0.46.60").value *= 2.;
    let inside = forecast(&spec).unwrap();
    for model in ["pooled", "within"] {
        assert_ne!(
            row(&reference, "cash_interest", model).point.value.unwrap(),
            row(&inside, "cash_interest", model).point.value.unwrap()
        );
    }
}

#[test]
fn arima_respects_ragged_publications_revisions_and_equation_specific_gaps() {
    let mut spec = fixture("2025-10-03", &["growth", "cash_interest"], &["arima"]);
    let day = &mut spec.decisions[0];
    day.id = "2025-10-27".into();
    day.decision = 20388;
    day.cutoff = 20387;
    let reference = forecast(&spec).unwrap();
    let growth = row(&reference, "growth", "arima");
    assert!((growth.level.unwrap() - 116_599_063.657_609_73).abs() < 0.01);
    let drivers = &growth.projection.as_ref().unwrap().drivers;
    assert_eq!(drivers[drivers.len() - 2], [0.0239106661, -0.0060465517]);

    // The later output revision is invisible at this cutoff.
    release(&mut spec, "q62.0").value = 0.20;
    assert_eq!(reference.rows, forecast(&spec).unwrap().rows);
    release(&mut spec, "q62.2").available = 20390;
    let delayed = forecast(&spec).unwrap();
    assert_eq!(growth, row(&delayed, "growth", "arima"));
    assert_ne!(
        row(&reference, "cash_interest", "arima")
            .point
            .value
            .unwrap(),
        row(&delayed, "cash_interest", "arima").point.value.unwrap()
    );

    release(&mut spec, "q62.0p").value = 0.10;
    let edited = forecast(&spec).unwrap();
    let edited_growth = row(&edited, "growth", "arima");
    assert_ne!(growth.level.unwrap(), edited_growth.level.unwrap());
    release(&mut spec, "q62.2").available = 20384;
    assert_eq!(
        edited_growth,
        row(&forecast(&spec).unwrap(), "growth", "arima")
    );

    spec.releases.retain(|r| r.id != "q45.2");
    let gap = forecast(&spec).unwrap();
    assert_eq!(edited_growth, row(&gap, "growth", "arima"));
    let cash = &row(&gap, "cash_interest", "arima").point;
    assert_eq!(cash.value, None);
    assert!(cash.reason.as_ref().unwrap().contains("ARIMA driver rate"));
}

fn local_debt(targets: &[&str]) -> QuarterlyForecastSpec {
    let mut spec = fixture("2025-12-30", targets, &["mixed", "nardl"]);
    let fcf = spec.targets.iter_mut().find(|t| t.name == "fcf").unwrap();
    let dynamics = fcf.dynamics.as_mut().unwrap();
    dynamics.names = vec!["debt".into()];
    dynamics.orders = vec![finstack_quant_econ::ArdlOrder { p: 1, q: 0 }];
    fcf.interactions.clear();
    spec
}

#[test]
fn local_forecasts_need_lagged_debt_but_no_macro_archive() {
    let mut spec = local_debt(&["fcf"]);
    spec.decisions[0].horizons = vec![0];
    let reference = forecast(&spec).unwrap();
    assert!(reference.decisions[0].paths.is_empty());
    assert!(reference.decisions[0].nowcast.is_none());
    for (model, expected) in [("mixed", 8_746_459.14), ("nardl", 10_343_786.79)] {
        let value = row(&reference, "fcf", model).point.value.unwrap();
        assert!((value - expected).abs() < 1., "{model}: {value}");
    }
    spec.releases.retain(|r| r.entity != "macro");
    let local = forecast(&spec).unwrap();
    assert_eq!(reference.decisions[0].fits, local.decisions[0].fits);
    assert_eq!(reference.rows, local.rows);
    spec.drivers.clear();
    spec.nowcast = None;
    assert_eq!(reference.rows, forecast(&spec).unwrap().rows);

    let encoded = serde_json::to_value(&local).unwrap();
    let fits = encoded["decisions"][0]["fits"].as_array().unwrap();
    let signed = fits.iter().find(|fit| fit["model"] == "nardl").unwrap();
    assert_eq!(signed["evidence"]["kind"], "dynamic");
    let equation = &signed["evidence"]["equation"];
    assert_eq!(equation["order"], serde_json::json!({"p":1,"q":0}));
    for field in [
        "terms",
        "coefficients",
        "excluded",
        "scores",
        "spectral_radius",
    ] {
        assert!(signed.get(field).is_none() && equation.get(field).is_some());
    }
    let decoded: ForecastRun = serde_json::from_value(encoded).unwrap();
    assert_eq!(decoded, local);
    spec.releases.retain(|r| r.name != "debt");
    let missing = forecast(&spec).unwrap();
    assert!(
        missing
            .rows
            .iter()
            .all(|r| r.point.value.is_none() && r.point.reason.is_some())
    );
}

#[test]
fn forecast_archive_gaps_affect_only_macro_equations_and_explicit_stresses() {
    let mut spec = local_debt(&["growth", "fcf"]);
    let full: QuarterlyForecastSpec =
        serde_json::from_str(include_str!("../../examples/quarterly_borrower.json")).unwrap();
    spec.scenarios = full.scenarios;
    let reference = forecast(&spec).unwrap();
    assert!(
        reference
            .rows
            .iter()
            .any(|r| r.target == "growth" && r.point.value.is_some())
    );
    assert!(
        reference
            .rows
            .iter()
            .any(|r| r.target == "fcf" && r.scenario == "downside" && r.point.value.is_some())
    );
    spec.releases.retain(|r| r.entity != "macro");
    let missing = forecast(&spec).unwrap();
    assert_eq!(reference.rows.len(), missing.rows.len());
    for (original, absent) in reference.rows.iter().zip(&missing.rows) {
        if original.target == "fcf" && original.scenario == "base" {
            assert!(original.point.value.is_some());
            assert_eq!(original, absent);
        } else {
            assert!(absent.point.value.is_none() && absent.point.reason.is_some());
        }
    }
}
