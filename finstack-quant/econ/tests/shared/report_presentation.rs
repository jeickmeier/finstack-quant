//! Report rendering checks cover inference, sample diagnostics and prediction labels under
//! per-call settings.
//! Fixed R report controls and export contracts in tests/reference/report_presentation.md.

use super::{close, regression, request, system};
use finstack_quant_core::table::TableColumnRole as Role;
use finstack_quant_econ::{LogitSpec, ReportFit, ReportModel, ReportOptions, logit, report};

#[test]
fn summaries_include_inference_sample_diagnostics_and_call_local_details() {
    let mut spec = regression("x", None);
    spec.scope = Some(ReportOptions {
        digits: Some(3),
        level: Some(0.9),
        log: Some(true),
        replication: Some(true),
        ..Default::default()
    });
    let out = report(&spec).unwrap();
    out.validate().unwrap();
    for view in [&out.text, &out.html, &out.latex] {
        assert!(view.contains("linear · n = 5 · rank = 2 · residual df = 3 · reference df = 3"));
        assert!(view.contains("Coefficient critical value = 2.353"));
        assert!(view.contains("R squared = 0.939"));
        assert!(view.contains("Coefficients · pointwise confidence intervals at level 0.9"));
        assert!(view.contains("Predictions · pointwise confidence intervals at level 0.9"));
        assert!(view.contains("Log · linear used 5 rows and 2 terms at level 0.9"));
        assert!(view.contains("Replication · finstack-quant-econ"));
    }
    assert!(out.text.contains("1\toutput\t5.900\t"));
    assert!(out.text.contains("\t4.881\t6.919\n"));
    assert!(out.html.contains(r#"<thead><tr><th scope="col">step</th>"#));
    assert!(
        out.html
            .contains("<tbody>\n<tr><td>1</td><td>output</td><td>5.900</td>")
    );
    assert!(out.latex.contains(r"\begin{tabular}{rlrrrr}"));
    assert!(out.latex.contains(r"1 & output & 5.900 & "));
}

#[test]
fn prediction_labels_are_escaped_for_each_format_and_csv_is_lossless() {
    let label = "y, \"Q1\"\n<x>&'|\t$#_{}%~^\\end{tabular}";
    let mut spec = regression("x", None);
    if let ReportModel::Linear { response, .. } = &mut spec.model {
        *response = label.into();
    }
    spec.options = Some(ReportOptions {
        level: Some(0.9),
        digits: Some(0),
        ..Default::default()
    });
    let out = report(&spec).unwrap();
    assert!(out.text.contains(r#"y, "Q1"\n<x>&'|\t"#));
    assert!(out.html.contains("&lt;x&gt;&amp;&#39;"));
    assert!(!out.html.contains("<x>"));
    assert!(
        out.latex
            .contains(r"\textless{}x\textgreater{}\&'\textbar{}")
    );
    assert!(out.latex.contains(
        r"\$\#\_\{\}\%\textasciitilde{}\textasciicircum{}\textbackslash{}end\{tabular\}"
    ));
    assert!(
        out.prediction_csv
            .starts_with("step,equation,estimate,std_error,lower,upper,level,band,simultaneous\n")
    );
    let mut csv = csv::Reader::from_reader(out.prediction_csv.as_bytes());
    let row = csv.records().next().unwrap().unwrap();
    assert_eq!(&row[0], "1");
    assert_eq!(&row[1], label);
    close(row[2].parse().unwrap(), 5.9);
    close(row[4].parse().unwrap(), 4.88123551980669);
    close(row[5].parse().unwrap(), 6.91876448019331);
    assert_eq!(&row[6], "0.9");
    assert_eq!(&row[7], "confidence");
    assert_eq!(&row[8], "false");
}

#[test]
fn point_prediction_omits_unavailable_intervals_and_does_not_duplicate_warnings() {
    let y = vec![0., 1., 1., 1.];
    let fit = logit(
        &[],
        &y,
        &LogitSpec {
            intercept: true,
            names: vec![],
            ridge: 0.,
        },
    )
    .unwrap();
    let mut spec = request(ReportModel::Logit {
        fit: Box::new(fit),
        x: vec![],
        y,
        response: "event".into(),
        predict: Some(vec![]),
    });
    spec.scope = Some(ReportOptions {
        log: Some(true),
        ..Default::default()
    });
    let out = report(&spec).unwrap();
    for view in [&out.text, &out.html, &out.latex] {
        assert!(view.contains("Predictions · intervals unavailable"));
        assert_eq!(
            view.matches("Logit stores no joint coefficient covariance")
                .count(),
            1
        );
    }
    assert!(out.text.contains("1\tevent\t0.7500\tNA\tNA\tNA\n"));
    let mut csv = csv::Reader::from_reader(out.prediction_csv.as_bytes());
    let row = csv.records().next().unwrap().unwrap();
    for i in [3, 4, 5] {
        assert_eq!(&row[i], "");
    }
    assert_eq!(&row[7], "unavailable");
}

#[test]
fn var_distinguishes_coefficient_and_prediction_coverage() {
    let mut spec = system();
    spec.scope = Some(ReportOptions {
        simultaneous: Some(true),
        ..Default::default()
    });
    let out = report(&spec).unwrap();
    out.validate().unwrap();
    for view in [&out.text, &out.html, &out.latex] {
        assert!(view.contains("horizon = 2"));
        assert!(view.contains("Coefficients · Bonferroni confidence intervals at level 0.68"));
        assert!(view.contains("Predictions · Bonferroni prediction intervals at level 0.68"));
        assert!(!view.contains("Replication ·"));
        assert!(!view.contains("Log ·"));
    }
}

#[test]
fn long_tables_identify_axes_measures_and_coverage_metadata() {
    let out = report(&system()).unwrap();
    let coefficients = out.to_table().unwrap();
    let predictions = out.to_prediction_table().unwrap();
    assert_eq!(
        coefficients.get_metadata()["source"],
        "econ.report.coefficients"
    );
    assert_eq!(
        predictions.get_metadata()["source"],
        "econ.report.predictions"
    );
    assert_eq!(
        coefficients.column("term").unwrap().role,
        Some(Role::Dimension)
    );
    assert_eq!(predictions.column("step").unwrap().role, Some(Role::Index));
    for table in [coefficients, predictions] {
        assert_eq!(table.get_metadata()["layout"], "long");
        assert_eq!(
            table.column("equation").unwrap().role,
            Some(Role::Dimension)
        );
        for name in ["estimate", "std_error", "lower", "upper"] {
            assert_eq!(table.column(name).unwrap().role, Some(Role::Measure));
        }
        for name in ["level", "band", "simultaneous"] {
            assert_eq!(table.column(name).unwrap().role, Some(Role::Attribute));
        }
    }
}

#[test]
fn stored_report_rejects_invalid_axes_and_statistics_before_export() {
    let value = serde_json::to_value(report(&regression("x", None)).unwrap()).unwrap();
    for (path, invalid) in [
        ("/coefficients", serde_json::json!([])),
        ("/predictions/0/equation", serde_json::json!("unknown")),
        ("/predictions/0/step", serde_json::json!(0)),
        ("/predictions/0/lower", serde_json::Value::Null),
        ("/coefficients/0/std_error", serde_json::json!(-1)),
        ("/coefficients/0/p_value", serde_json::json!(1.1)),
        ("/residual_df", serde_json::json!(1)),
        ("/reference_df", serde_json::json!(0)),
        ("/design", serde_json::json!([1.])),
        ("/residuals", serde_json::json!([1.])),
        ("/weights", serde_json::json!([1., 1., 0., 1., 1.])),
        ("/rows", serde_json::json!([0])),
        ("/rows", serde_json::json!([1, 0, 2, 3, 0])),
    ] {
        let mut malformed = value.clone();
        *malformed.pointer_mut(path).unwrap() = invalid;
        let stored: ReportFit = serde_json::from_value(malformed).unwrap();
        assert!(stored.validate().is_err(), "{path}");
        assert!(stored.to_table().is_err(), "{path}");
        assert!(stored.to_prediction_table().is_err(), "{path}");
    }
}
