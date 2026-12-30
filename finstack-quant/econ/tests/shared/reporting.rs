//! Regression report checks preserve column order across selections and retain missing
//! inference for exact fits.
//! Independent R, matrix and hand controls in tests/reference/reporting.md.
#[path = "report_presentation.rs"]
mod report_presentation;
#[path = "reporting_series.rs"]
mod series;
#[path = "reporting_states.rs"]
mod states;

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
    assert_eq!(out.to_prediction_table().unwrap().get_row_count(), 1);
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
    assert_eq!(out.to_prediction_table().unwrap().get_row_count(), 0);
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
    assert_eq!(table.get_row_count(), 10);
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

fn request(model: ReportModel) -> ReportSpec {
    ReportSpec {
        model,
        options: None,
        scope: None,
    }
}

#[test]
fn count_uses_requested_information_at_the_same_exposure() {
    use finstack_quant_econ::{CountModel, CountSpec};
    for (robust, std_error) in [(false, 0.3535533905932738), (true, 0.46770717334674267)] {
        let out = report(&request(ReportModel::Count {
            spec: Box::new(CountSpec {
                model: CountModel::Poisson,
                names: vec![],
                x: vec![vec![]; 4],
                y: vec![0., 1., 2., 5.],
                offset: None,
                exposure: Some(vec![2.; 4]),
            }),
            response: "events".into(),
            robust,
        }))
        .unwrap();
        assert_eq!(out.terms, ["intercept"]);
        close(out.coefficients[0].estimate, 0.);
        close(out.coefficients[0].std_error.unwrap(), std_error);
        close(out.log_likelihood.unwrap(), -7.935461478862429);
        close(out.residuals.unwrap()[3], 3.);
        assert_eq!(out.residual_df, Some(3));
    }
}

#[test]
fn censoring_separates_latent_slopes_and_observed_means() {
    use finstack_quant_econ::{CensoredModel, CensoredSpec};
    // First two-sided example of the limited-outcome golden, with its declared tolerance.
    let out = report(&request(ReportModel::Censored {
        spec: Box::new(CensoredSpec {
            model: CensoredModel::Normal,
            names: vec!["x".into()],
            x: [vec![vec![-1.]; 5], vec![vec![0.]; 5], vec![vec![1.]; 5]].concat(),
            y: vec![
                -2., -1., 0., 1., -1., 0., 1., -2., 0., 2., 2., 0., 1., 2., -1.,
            ],
            lower: Some(-2.),
            upper: Some(2.),
        }),
        response: "volume".into(),
    }))
    .unwrap();
    assert!((out.coefficients[1].estimate - 1.0170206600087794).abs() < 2e-5);
    assert!((out.fitted.unwrap()[0] + 0.598679175878297).abs() < 2e-5);
    assert!((out.log_likelihood.unwrap() + 24.36393547299503).abs() < 2e-5);
    assert!((out.aic.unwrap() - 54.72787094599006).abs() < 4e-5);
}

#[test]
fn choice_preserves_ordered_thresholds_and_category_coding() {
    use finstack_quant_econ::{ChoiceEffects, ChoiceModel, ChoiceSpec};
    let spec = ChoiceSpec {
        model: ChoiceModel::BinaryProbit,
        categories: vec!["no".into(), "yes".into()],
        x: vec![vec![]; 4],
        names: vec![],
        y: vec![0, 1, 1, 1],
        effects: ChoiceEffects::Average,
        brant: false,
        omit: None,
        threshold: None,
    };
    let binary = report(&request(ReportModel::Choice {
        spec: Box::new(spec.clone()),
        response: "purchase".into(),
    }))
    .unwrap();
    close(binary.coefficients[0].estimate, 0.6744897501960817);
    close(binary.null_log_likelihood.unwrap(), -2.249340578475233);
    close(binary.fitted.unwrap()[0], 0.75);
    for model in [ChoiceModel::OrderedLogit, ChoiceModel::MultinomialLogit] {
        let multi = report(&request(ReportModel::Choice {
            spec: Box::new(ChoiceSpec {
                model,
                categories: vec!["low".into(), "medium".into(), "high".into()],
                x: vec![vec![]; 6],
                y: vec![0, 0, 1, 1, 2, 2],
                ..spec.clone()
            }),
            response: "priority".into(),
        }))
        .unwrap();
        close(multi.log_likelihood.unwrap(), -6.591673732008658);
        close(multi.null_log_likelihood.unwrap(), -6.591673732008658);
        assert!(multi.fitted.is_none() && multi.residuals.is_none());
        if model == ChoiceModel::OrderedLogit {
            assert_eq!(multi.terms, ["cut[1]", "cut[2]"]);
            close(multi.coefficients[0].estimate, -std::f64::consts::LN_2);
            close(multi.coefficients[1].estimate, std::f64::consts::LN_2);
        } else {
            close(multi.coefficients[0].estimate, 0.);
            close(multi.coefficients[1].estimate, 0.);
        }
    }
}

#[test]
fn huber_retains_original_response_units_and_reports_point_predictions() {
    use finstack_quant_econ::{RobustSpec, robust};
    let spec = RobustSpec {
        names: vec!["x".into()],
        intercept: true,
        tuning: 1.345,
        tolerance: 1e-8,
        max_iterations: 100,
        bootstrap: None,
    };
    let fit = robust(&[-2., -1., 0., 1., 2.], &[-3., -2., 2., 4., 9.], &spec).unwrap();
    let out = report(&request(ReportModel::Robust {
        fit: Box::new(fit),
        response: "output".into(),
        predict: Some(vec![3.]),
    }))
    .unwrap();
    close(out.coefficients[0].estimate, 2.);
    close(out.coefficients[1].estimate, 3.);
    close(out.residuals.unwrap()[1], -1.);
    close(out.predictions[0].estimate.unwrap(), 11.);
    assert_eq!(out.coefficient_band, ReportBand::Unavailable);
    assert!(out.predictions[0].lower.is_none());
    assert!(out.weights.is_none());
}

#[test]
fn quantile_percentiles_preserve_axes_and_forbid_relabelling() {
    use finstack_quant_econ::{BootstrapSpec, QuantileSpec, quantile};
    let fit = quantile(
        &[0., 1., 0., 1., 0., 1., 0., 1., 0., 1.],
        &[0., 2., 1., 4., 2., 8., 3., 15., 4., 19.],
        &QuantileSpec {
            names: vec!["x".into()],
            intercept: true,
            quantiles: vec![0.25, 0.75],
            bootstrap: Some(BootstrapSpec {
                seed: 11,
                replications: 24,
                level: 0.9,
                clusters: Some(vec![1, 1, 2, 2, 3, 3, 4, 4, 5, 5]),
            }),
        },
    )
    .unwrap();
    let mut spec = request(ReportModel::Quantile {
        fit: Box::new(fit),
        response: "y".into(),
        predict: Some(vec![0., 1.]),
    });
    let out = report(&spec).unwrap();
    assert_eq!(out.equations, ["y [q=0.25]", "y [q=0.75]"]);
    close(out.level, 0.9);
    assert_eq!(out.coefficient_band, ReportBand::Percentile);
    close(out.coefficients[1].lower.unwrap(), 2.);
    close(out.coefficients[2].upper.unwrap(), 4.);
    close(out.coefficients[3].std_error.unwrap(), 4.035844828317966);
    assert!(out.coefficients[3].statistic.is_none());
    for (r, value) in out.predictions.iter().zip([1., 3., 4., 15.]) {
        close(r.estimate.unwrap(), value);
    }
    assert_eq!(out.predictions.len(), 4);
    assert_eq!(out.to_table().unwrap().get_row_count(), 4);
    assert!(out.csv.contains("percentile"));
    let mut malformed = out;
    malformed.simultaneous = true;
    assert!(malformed.to_table().is_err());
    spec.scope = Some(ReportOptions {
        level: Some(0.95),
        ..Default::default()
    });
    assert!(report(&spec).is_err());
    spec.scope = Some(ReportOptions {
        simultaneous: Some(true),
        ..Default::default()
    });
    assert!(report(&spec).is_err());
    spec.scope = None;
    if let ReportModel::Quantile { fit, .. } = &mut spec.model {
        fit.uncertainty.as_mut().unwrap().successful.pop();
    }
    assert!(report(&spec).is_err());
}

#[test]
fn arima_keeps_scored_rows_and_adjusts_intervals_across_horizons() {
    use finstack_quant_econ::{ArimaSpec, arima};
    let fit = arima(
        &[1., 1., 0., 0., 1.],
        &ArimaSpec {
            p: 1,
            d: 0,
            q: 0,
            intercept: false,
            select_p: false,
            horizon: 2,
        },
    )
    .unwrap();
    let mut spec = request(ReportModel::Arima {
        fit: Box::new(fit),
        response: "level".into(),
    });
    let out = report(&spec).unwrap();
    assert_eq!(out.rows, [1, 2, 3, 4]);
    close(out.level, 0.68);
    close(out.coefficients[0].estimate, 0.5);
    close(out.log_likelihood.unwrap(), -3.7140956267952383);
    close(out.predictions[0].estimate.unwrap(), 0.5);
    close(out.predictions[1].estimate.unwrap(), 0.25);
    close(out.predictions[1].upper.unwrap(), 0.9308587689035247);
    spec.scope = Some(ReportOptions {
        simultaneous: Some(true),
        ..Default::default()
    });
    let simultaneous = report(&spec).unwrap();
    close(
        simultaneous.predictions[1].upper.unwrap(),
        1.2119867356132077,
    );
    if let ReportModel::Arima { fit, .. } = &mut spec.model {
        fit.forecast_variance[0] = 2.;
    }
    assert!(report(&spec).is_err());
}

#[test]
fn gjr_boundary_reports_variance_without_inventing_errors() {
    use finstack_quant_econ::{GarchModel, GarchSpec, VolatilitySpec, garch};
    // Independent constrained SLSQP fit from volatility.py of the econ goldens.
    let fit = garch(
        &[
            0.003, -0.002, 0.009, 0.009, -0.008, -0.002, 0.002, 0., 0.005, 0.009, -0.007, 0.,
            -0.007, -0.005, -0.007, 0.001, 0.007, 0.008, -0.008, -0.003, -0.003, 0.008, -0.005,
            0.007,
        ],
        &GarchSpec {
            model: GarchModel::GjrGarch,
            ..Default::default()
        },
    )
    .unwrap();
    let mut spec = request(ReportModel::Garch {
        fit: Box::new(fit),
        response: "variance".into(),
        forecast: VolatilitySpec {
            horizon: 1,
            seed: 42,
            simulations: 1000,
        },
    });
    let out = report(&spec).unwrap();
    assert_eq!(out.coefficient_band, ReportBand::Unavailable);
    close(out.log_likelihood.unwrap(), 89.5011802648649);
    assert!((out.predictions[0].estimate.unwrap() - 5.069066681934672e-5).abs() < 1e-10);
    assert!(out.predictions[0].lower.is_none());
    if let ReportModel::Garch { fit, .. } = &mut spec.model {
        fit.names.swap(0, 1);
    }
    assert!(report(&spec).is_err());
}

#[test]
fn fixed_effects_retain_original_units_and_count_absorbed_parameters() {
    use finstack_quant_econ::{FeSpec, PanelIndex};
    let mut spec = request(ReportModel::FixedEffects {
        spec: Box::new(FeSpec {
            names: vec!["x".into()],
            panel: PanelIndex {
                entities: vec![1, 1, 1, 2, 2, 2, 3],
                periods: vec![1, 2, 3, 1, 2, 3, 1],
                time_effects: false,
            },
            covariance: Covariance::Classical,
            level: 0.95,
        }),
        x: vec![-1., 0., 1., -1., 0., 1., 8.],
        y: vec![1., 4., 7., 2., 2., 4., 100.],
        response: "output".into(),
    });
    let out = report(&spec).unwrap();
    assert_eq!(out.rows, [0, 1, 2, 3, 4, 5]);
    assert_eq!(
        (out.n_obs, out.rank, out.reference_df),
        (6, Some(3), Some(3))
    );
    assert_eq!(out.terms, ["x"]);
    assert_eq!(out.design.unwrap(), [-1., 0., 1., -1., 0., 1.]);
    assert_eq!(out.response.unwrap(), [1., 4., 7., 2., 2., 4.]);
    close(out.fitted.unwrap()[0], 2.);
    close(out.residuals.unwrap()[3], 1.3333333333333333);
    close(out.coefficients[0].estimate, 2.);
    close(out.coefficients[0].p_value.unwrap(), 0.049063489172975094);
    close(out.coefficients[0].lower.unwrap(), 0.015396045637296796);
    close(out.log_likelihood.unwrap(), -7.759687914385316);
    close(out.null_log_likelihood.unwrap(), -12.588001651687618);
    close(out.aic.unwrap(), 23.519375828770634);
    close(out.bic.unwrap(), 22.686413705682853);
    close(out.r_squared.unwrap(), 0.8);
    assert_eq!(out.prediction_band, ReportBand::Unavailable);
    if let ReportModel::FixedEffects { spec, .. } = &mut spec.model {
        spec.panel.periods[0] = 2;
    }
    assert!(report(&spec).is_err());
}

#[test]
fn iv_reports_structural_residuals_and_simultaneous_t_bounds() {
    use finstack_quant_econ::IvSpec;
    let mut spec = request(ReportModel::Iv {
        spec: Box::new(IvSpec {
            controls: vec!["baseline".into()],
            instruments: vec!["assignment".into(), "encouragement".into()],
            treatment: "participation".into(),
            intercept: true,
            covariance: Covariance::Classical,
            level: 0.95,
            panel: None,
        }),
        controls: vec![1., 1., 1., 1., -1., -1., -1., -1.],
        y: vec![25., 19., 9., 3., 5., -1., 9., 3.],
        treatment: vec![6., 4., 2., 0., 0., -2., 0., -2.],
        instruments: vec![
            1., 2., 1., 0., -1., 0., -1., -2., 1., 2., 1., 0., -1., 0., -1., -2.,
        ],
        response: "output".into(),
    });
    spec.scope = Some(ReportOptions {
        simultaneous: Some(true),
        replication: Some(true),
        terms: Some(vec![
            "participation".into(),
            "intercept".into(),
            "baseline".into(),
        ]),
        ..Default::default()
    });
    let out = report(&spec).unwrap();
    assert_eq!(out.terms, ["participation", "intercept", "baseline"]);
    assert_eq!(&out.design.unwrap()[..6], &[6., 1., 1., 4., 1., 1.]);
    close(out.fitted.unwrap()[0], 23.);
    close(out.residuals.unwrap()[0], 2.);
    close(out.coefficients[0].estimate, 3.);
    close(out.coefficients[0].std_error.unwrap(), 0.6324555320336759);
    close(out.coefficients[0].lower.unwrap(), 0.7648321343988549);
    close(out.coefficients[0].upper.unwrap(), 5.235167865601145);
    assert_eq!(out.reference_df, Some(5));
    assert!(out.replication.unwrap().contains("F(2, 4)"));
    assert!(out.log_likelihood.is_none() && out.aic.is_none() && out.bic.is_none());
    if let ReportModel::Iv { instruments, .. } = &mut spec.model {
        instruments.pop();
    }
    assert!(report(&spec).is_err());
}

#[test]
fn absorbed_iv_preserves_cluster_reference_and_missing_first_stage_test() {
    use finstack_quant_econ::{IvSpec, PanelIndex};
    let spec = request(ReportModel::Iv {
        spec: Box::new(IvSpec {
            controls: vec![],
            instruments: vec!["assignment".into()],
            treatment: "x".into(),
            intercept: false,
            covariance: Covariance::Cr0,
            level: 0.95,
            panel: Some(PanelIndex {
                entities: vec![3, 1, 1, 1, 2, 2, 2],
                periods: vec![1, 1, 2, 3, 1, 2, 3],
                time_effects: false,
            }),
        }),
        controls: vec![],
        y: vec![100., 1., 4., 7., 2., 2., 4.],
        treatment: vec![8., -1., 0., 1., -1., 0., 1.],
        instruments: vec![8., -1., 0., 1., -1., 0., 1.],
        response: "output".into(),
    });
    let out = report(&spec).unwrap();
    assert_eq!(out.rows, [1, 2, 3, 4, 5, 6]);
    assert_eq!(
        (out.rank, out.residual_df, out.reference_df),
        (Some(3), Some(3), Some(1))
    );
    assert_eq!(out.design.unwrap(), [-1., 0., 1., -1., 0., 1.]);
    close(out.fitted.unwrap()[0], 2.);
    close(
        out.coefficients[0].std_error.unwrap(),
        std::f64::consts::FRAC_1_SQRT_2,
    );
    assert!(
        out.warnings
            .iter()
            .any(|s| s.contains("First-stage test unavailable"))
    );
}

#[test]
fn linear_report_preserves_weak_signal_and_scale_invariant_weights() {
    let x = vec![-1., 0., 1.];
    let build = |y: Vec<f64>, weights: Option<Vec<f64>>| {
        let fit = linear(
            &x,
            &y,
            &LinearSpec {
                names: vec!["x".into()],
                intercept: true,
                covariance: Covariance::Classical,
                level: 0.95,
                weights: weights.clone(),
                periods: None,
                clusters: None,
                other_clusters: None,
            },
        )
        .unwrap();
        report(&request(ReportModel::Linear {
            fit: Box::new(fit),
            x: x.clone(),
            y,
            response: "output".into(),
            weights,
            predict: None,
        }))
        .unwrap()
    };
    let tiny = build(vec![1., -2., 1.000000001], None);
    assert!((tiny.r_squared.unwrap() - 8.33333471e-20).abs() < 1e-25);
    let weighted = build(vec![1., -2., 1.], Some(vec![1e308, 1e308, 1e308]));
    assert_eq!(weighted.weights.unwrap(), [1e308, 1e308, 1e308]);
    close(weighted.r_squared.unwrap(), 0.);
    close(weighted.log_likelihood.unwrap(), -5.296536370453936);
    close(weighted.null_log_likelihood.unwrap(), -5.296536370453936);
}
