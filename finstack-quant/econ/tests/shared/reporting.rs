//! Independent R, matrix and hand controls in tests/golden/reporting.md.
use finstack_quant_core::table::TableColumnData;
use finstack_quant_econ::{
    BvarSpec, Covariance, LinearSpec, LogitSpec, ReportBand, ReportModel, ReportOptions,
    ReportSpec, VarSpec, bvar, linear, logit, report, var,
};
fn close(value: f64, expected: f64) {
    assert!((value - expected).abs() < 1e-9, "{value} vs {expected}");
}
fn regression(name: &str, weights: Option<Vec<f64>>) -> ReportSpec {
    let x = vec![-2., -1., 0., 1., 2.];
    let y = vec![0., 0., 2., 3., 5.];
    let fit = linear(
        &x,
        &y,
        &LinearSpec {
            names: vec![name.into()],
            intercept: true,
            covariance: Covariance::Hc0,
            level: 0.95,
            weights: weights.clone(),
            periods: None,
            clusters: None,
            other_clusters: None,
        },
    )
    .unwrap();
    ReportSpec {
        model: ReportModel::Linear {
            fit: Box::new(fit),
            x,
            y,
            response: "output".into(),
            weights,
            predict: Some(vec![3.]),
        },
        options: None,
        scope: None,
    }
}
#[test]
fn scope_reorders_all_columns_and_recomputes_only_supported_bounds() {
    let mut spec = regression("x", None);
    let initial = report(&spec).unwrap();
    close(initial.level, 0.95);
    close(initial.critical.unwrap(), 3.182446305283708);
    close(initial.coefficients[0].lower.unwrap(), 1.33244443124);
    spec.scope = Some(ReportOptions {
        level: Some(0.9),
        terms: Some(vec!["x".into(), "intercept".into()]),
        digits: Some(3),
        replication: Some(true),
        log: Some(true),
        ..Default::default()
    });
    let out = report(&spec).unwrap();
    assert_eq!(out.terms, ["x", "intercept"]);
    assert_eq!(out.n_obs, 5);
    assert_eq!(out.reference_df, Some(3));
    assert_eq!(
        out.design.as_deref().unwrap(),
        [-2., 1., -1., 1., 0., 1., 1., 1., 2., 1.]
    );
    close(out.critical.unwrap(), 2.353363434801825);
    close(out.coefficients[0].estimate, 1.3);
    close(out.coefficients[0].lower.unwrap(), 0.9161780392726651);
    close(out.coefficients[1].upper.unwrap(), 2.4936456786760512);
    close(out.fitted.as_ref().unwrap()[0], -0.6);
    close(out.residuals.as_ref().unwrap()[1], -0.7);
    close(out.log_likelihood.unwrap(), -3.309373334448933);
    close(out.null_log_likelihood.unwrap(), -10.297027279678524);
    close(out.r_squared.unwrap(), 0.9388888888888889);
    close(out.aic.unwrap(), 12.618746668897867);
    close(out.bic.unwrap(), 11.447060406200166);
    close(out.predictions[0].estimate.unwrap(), 5.9);
    close(out.predictions[0].lower.unwrap(), 4.88123551980669);
    close(out.predictions[0].upper.unwrap(), 6.91876448019331);
    assert_eq!(out.prediction_band, ReportBand::Confidence);
    assert!(out.replication.is_some());
    assert!(out.text.contains("1.300"));
    assert!(!out.log.is_empty());
    assert_eq!(out.to_prediction_table().unwrap().row_count, 1);
    assert_eq!(
        serde_json::from_str::<finstack_quant_econ::ReportFit>(
            &serde_json::to_string(&out).unwrap()
        )
        .unwrap(),
        out
    );
}
#[test]
fn exact_fit_keeps_missing_coefficient_inference_and_rejects_prediction() {
    let x = vec![-1., 0., 1., 2.];
    let y = vec![-1., 1., 3., 5.];
    let fit = linear(
        &x,
        &y,
        &LinearSpec {
            names: vec!["x".into()],
            intercept: true,
            covariance: Covariance::Classical,
            level: 0.95,
            weights: None,
            periods: None,
            clusters: None,
            other_clusters: None,
        },
    )
    .unwrap();
    let mut spec = ReportSpec {
        model: ReportModel::Linear {
            fit: Box::new(fit),
            x,
            y,
            response: "output".into(),
            weights: None,
            predict: None,
        },
        options: Some(ReportOptions {
            level: Some(0.8),
            ..Default::default()
        }),
        scope: None,
    };
    let out = report(&spec).unwrap();
    assert!(out.log_likelihood.is_none());
    assert_eq!(out.coefficient_band, ReportBand::Unavailable);
    assert_eq!(out.coefficients[1].lower, None);
    assert_eq!(out.to_prediction_table().unwrap().row_count, 0);
    assert_eq!(
        out.to_table().unwrap().column("upper").unwrap().data,
        TableColumnData::NullableFloat64(vec![None, None])
    );
    if let ReportModel::Linear { predict, .. } = &mut spec.model {
        *predict = Some(vec![1.]);
    }
    assert!(report(&spec).is_err());
}
#[test]
fn csv_round_trip_preserves_labels_and_precision_across_renderers() {
    let term = "π, \"tax\"\n<b>&_{}%";
    let mut spec = regression(term, None);
    spec.options = Some(ReportOptions {
        digits: Some(0),
        ..Default::default()
    });
    let out = report(&spec).unwrap();
    let mut csv = csv::Reader::from_reader(out.csv.as_bytes());
    let row = csv.records().nth(1).unwrap().unwrap();
    assert_eq!(&row[1], term);
    close(row[2].parse().unwrap(), 1.3);
    close(row[3].parse().unwrap(), 0.163095064303);
    assert!(out.html.contains("&lt;b&gt;&amp;"));
    assert!(out.html.contains("&quot;tax&quot;"));
    assert!(!out.html.contains("<b>"));
    assert!(out.latex.contains(r"\&\_\{\}\%"));
    assert!(out.text.contains(r"\n<b>"));
    spec.scope = Some(ReportOptions {
        digits: Some(15),
        ..Default::default()
    });
    assert_eq!(report(&spec).unwrap().csv, out.csv);
}
#[test]
fn analytic_weight_likelihood_includes_normalization() {
    let mut spec = regression("x", Some(vec![1., 2., 1., 3., 2.]));
    let out = report(&spec).unwrap();
    close(out.log_likelihood.unwrap(), -3.227684029882674);
    close(out.null_log_likelihood.unwrap(), -10.49298431704343);
    close(out.r_squared.unwrap(), 0.9453125);
    close(out.aic.unwrap(), 12.455368059765348);
    if let ReportModel::Linear { weights, .. } = &mut spec.model {
        *weights = Some(vec![1., 1., 1., 1., 1.]);
    }
    assert!(report(&spec).is_err());
    if let ReportModel::Linear { weights, .. } = &mut spec.model {
        *weights = None;
    }
    assert!(report(&spec).is_err());
}
#[test]
fn concurrent_scopes_and_failure_leave_base_options_unchanged() {
    let mut spec = regression("x", None);
    spec.options = Some(ReportOptions {
        level: Some(0.9),
        ..Default::default()
    });
    let mut other = spec.clone();
    other.scope = Some(ReportOptions {
        level: Some(0.95),
        simultaneous: Some(true),
        log: Some(true),
        ..Default::default()
    });
    std::thread::scope(|scope| {
        let one = scope.spawn(|| report(&spec).unwrap());
        let two = scope.spawn(|| report(&other).unwrap());
        let first = one.join().unwrap();
        let second = two.join().unwrap();
        close(first.critical.unwrap(), 2.353363434801825);
        close(second.critical.unwrap(), 4.176534846104503);
        assert!(second.simultaneous && !second.log.is_empty() && first.log.is_empty());
    });
    other.scope = Some(ReportOptions {
        terms: Some(vec!["x".into(), "x".into()]),
        ..Default::default()
    });
    assert!(report(&other).is_err());
    other.scope = None;
    let after = report(&other).unwrap();
    assert!(!after.simultaneous && after.log.is_empty());
    close(after.critical.unwrap(), 2.353363434801825);
}
#[test]
fn logit_micro_default_and_probability_prediction() {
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
    let mut spec = ReportSpec {
        model: ReportModel::Logit {
            fit: Box::new(fit),
            x: vec![],
            y,
            response: "event".into(),
            predict: Some(vec![]),
        },
        options: None,
        scope: None,
    };
    let out = report(&spec).unwrap();
    close(out.level, 0.9);
    close(out.critical.unwrap(), 1.644853626951472);
    close(out.coefficients[0].estimate, 1.0986122886681098);
    close(out.coefficients[0].lower.unwrap(), -0.8007010799278189);
    close(out.coefficients[0].upper.unwrap(), 2.9979256572640383);
    close(out.null_log_likelihood.unwrap(), -2.249340578475233);
    close(out.predictions[0].estimate.unwrap(), 0.75);
    assert!(out.predictions[0].lower.is_none());
    assert_eq!(out.prediction_band, ReportBand::Unavailable);
    if let ReportModel::Logit { y, .. } = &mut spec.model {
        *y = vec![0., 0., 1., 1.];
    }
    assert!(report(&spec).is_err());
}
fn system() -> ReportSpec {
    let x = vec![
        4., 1., 6., 3., 5., 2., 3., 0., 7., 3., 5., 4., 1., 2., 8., 2., 3., 1., 9., 4., 5., 0., 6.,
        2.,
    ];
    let fit = var(
        &x,
        &VarSpec {
            names: vec!["output".into(), "prices".into()],
            lags: 2,
            intercept: true,
            horizon: 2,
        },
    )
    .unwrap();
    ReportSpec {
        model: ReportModel::Var {
            fit: Box::new(fit),
            x,
            history: None,
        },
        options: None,
        scope: None,
    }
}
#[test]
fn two_equation_var_named_matrices_and_gaussian_prediction() {
    let mut spec = system();
    let out = report(&spec).unwrap();
    close(out.level, 0.68);
    close(out.critical.unwrap(), 0.994457883209753);
    assert_eq!(
        out.terms,
        [
            "intercept",
            "L1.output",
            "L1.prices",
            "L2.output",
            "L2.prices"
        ]
    );
    assert_eq!(out.n_obs, 10);
    assert_eq!(out.residual_df, Some(5));
    assert_eq!(&out.design.as_ref().unwrap()[..5], &[1., 6., 3., 4., 1.]);
    let table = out.to_table().unwrap();
    assert_eq!(table.row_count, 10);
    let TableColumnData::Float64(estimates) = &table.column("estimate").unwrap().data else {
        unreachable!("system coefficients are numeric")
    };
    let TableColumnData::NullableFloat64(errors) = &table.column("std_error").unwrap().data else {
        unreachable!("coefficient errors are nullable")
    };
    let reference = [
        (12.215888739646292, 3.7264663529398376),
        (-0.6401080143272889, 0.39989616859321997),
        (-0.7578809417207674, 0.5781907241169251),
        (0.0072783747481531165, 0.38019152395705047),
        (-0.9694985448847094, 0.7249508965482515),
        (5.689178979180658, 1.9559183970358462),
        (-0.3910888179986568, 0.2098943607631321),
        (-0.20815564137004705, 0.3034762069979783),
        (0.19953408327736746, 0.19955194161837514),
        (-1.016370047011417, 0.3805065338608863),
    ];
    for ((&estimate, &error), (beta, se)) in estimates.iter().zip(errors).zip(reference) {
        close(estimate, beta);
        close(error.unwrap(), se);
    }
    assert_eq!(out.coefficients[7].term, "L1.prices");
    assert_eq!(out.coefficients[7].equation, "prices");
    close(out.log_likelihood.unwrap(), -29.700305735489522);
    close(out.null_log_likelihood.unwrap(), -38.170786730607354);
    close(out.aic.unwrap(), 85.40061147097904);
    close(out.bic.unwrap(), 89.33421767990164);
    close(out.predictions[0].estimate.unwrap(), 6.89587064398179);
    close(out.predictions[1].upper.unwrap(), 4.694640042551599);
    assert_eq!(out.prediction_band, ReportBand::Prediction);
    assert_eq!(out.horizon, 2);
    if let ReportModel::Var { history, .. } = &mut spec.model {
        *history = Some(vec![0., 1., 0., 1.]);
    }
    let next = report(&spec).unwrap();
    close(next.predictions[0].estimate.unwrap(), 10.488509253040815);
    close(next.predictions[1].estimate.unwrap(), 4.464653290799193);
}
#[test]
fn bayesian_stored_predictive_bands_require_draws_for_new_coverage() {
    let input = BvarSpec {
        model: VarSpec {
            names: vec!["x".into()],
            lags: 1,
            intercept: false,
            horizon: 1,
        },
        x: vec![1., -1., 1., 0., 1., -1.],
        own_lag: vec![0.],
        tightness: vec![1.],
        decay: 0.,
        scales: Some(vec![1.]),
        seed: 7,
        draws: 32,
        retain_draws: false,
        actuals: None,
    };
    let mut spec = ReportSpec {
        model: ReportModel::Bvar {
            fit: Box::new(bvar(&input).unwrap()),
        },
        options: None,
        scope: None,
    };
    let out = report(&spec).unwrap();
    close(out.level, 0.8);
    assert_eq!(out.coefficient_band, ReportBand::Credible);
    close(out.coefficients[0].estimate, -0.6);
    close(out.coefficients[0].std_error.unwrap(), 0.32659863237109044);
    close(out.coefficients[0].lower.unwrap(), -0.99507903103403);
    spec.scope = Some(ReportOptions {
        level: Some(0.9),
        ..Default::default()
    });
    assert!(report(&spec).unwrap_err().to_string().contains("retained"));
    spec.model = ReportModel::Bvar {
        fit: Box::new(
            bvar(&BvarSpec {
                retain_draws: true,
                ..input
            })
            .unwrap(),
        ),
    };
    let updated = report(&spec).unwrap();
    close(updated.coefficients[0].upper.unwrap(), -0.07404038908790644);
    assert!(updated.predictions[0].lower.is_some());
}
#[test]
fn malformed_data_and_invalid_requests_fail_closed() {
    let mut exhausted = system();
    if let ReportModel::Var { fit, .. } = &mut exhausted.model {
        fit.spec.horizon = usize::MAX;
    }
    let message = report(&exhausted).unwrap_err().to_string();
    assert!(message.contains("post-estimation") && message.contains("work limit"));
    let mut bad_covariance = system();
    if let ReportModel::Var { fit, .. } = &mut bad_covariance.model {
        fit.forecast_covariance[0] = 1.;
    }
    assert!(report(&bad_covariance).is_err());
    let mut spec = system();
    if let ReportModel::Var { x, .. } = &mut spec.model {
        x[3] = 99.;
    }
    assert!(report(&spec).is_err());
    for options in [
        ReportOptions {
            level: Some(1.),
            ..Default::default()
        },
        ReportOptions {
            digits: Some(16),
            ..Default::default()
        },
    ] {
        assert!(
            report(&ReportSpec {
                scope: Some(options),
                ..regression("x", None)
            })
            .is_err()
        );
    }
}
