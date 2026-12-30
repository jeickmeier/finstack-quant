//! Time-series report checks track gaps, original rows and the accumulation of uncertainty
//! across forecast steps.
//! Independent controls in tests/reference/reporting_series.md.
use super::close;
use finstack_quant_econ::{
    ArdlOrder, ArdlPredictionSpec, ArdlSpec, ReportBand, ReportModel, ReportOptions, ReportSpec,
    SarimaCriterion, SarimaFixed, SarimaMethod, SarimaOrder, SarimaSearch, SarimaSpec, SarimaTerm,
    report,
};

#[test]
fn distributed_lags_preserve_calendar_gaps_and_original_rows() {
    let spec = ReportSpec {
        model: ReportModel::Ardl {
            spec: Box::new(ArdlSpec {
                names: vec!["x".into()],
                orders: vec![ArdlOrder { p: 1, q: 0 }],
                seasonal: false,
                start: None,
            }),
            // The final quarter is first in the file. Quarter 6 is missing.
            periods: vec![10, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
            x: vec![10., 0., 1., 2., 3., 4., 5., 6., 7., 8., 9.],
            y: vec![
                Some(18.),
                Some(2.),
                Some(2.),
                Some(5.),
                Some(7.),
                Some(8.),
                Some(12.),
                None,
                Some(11.),
                Some(13.),
                Some(14.),
            ],
            response: "y".into(),
            predict: Some(Box::new(ArdlPredictionSpec {
                history: vec![(10, 18.)],
                drivers: vec![(11, vec![11.]), (12, vec![12.])],
                end: 12,
            })),
        },
        options: None,
        scope: None,
    };
    let out = report(&spec).unwrap();
    assert_eq!(out.rows, [2, 3, 4, 5, 6, 9, 10, 0]);
    assert_eq!(out.terms, ["intercept", "outcome[1]", "x[t-0]"]);
    assert_eq!(out.response.unwrap(), [2., 5., 7., 8., 12., 13., 14., 18.]);
    assert_eq!(
        out.design.unwrap(),
        [
            1., 2., 1., 1., 2., 2., 1., 5., 3., 1., 7., 4., 1., 8., 5., 1., 11., 8., 1., 13., 9.,
            1., 14., 10.
        ]
    );
    close(out.bic.unwrap(), 34.40059432947172);
    close(out.spectral_radius.unwrap(), 0.4779411764706);
    close(out.coefficients[1].std_error.unwrap(), 0.8446926203285);
    assert_eq!(out.reference_df, Some(5));
    assert_eq!(out.horizon, 2);
    assert_eq!(out.prediction_band, ReportBand::Unavailable);
    close(out.predictions[0].estimate.unwrap(), 19.72058823529412);
    close(out.predictions[1].estimate.unwrap(), 21.4032223183391);
    assert!(
        out.predictions
            .iter()
            .all(|p| p.lower.is_none() && p.upper.is_none() && p.std_error.is_none())
    );
}

fn seasonal() -> SarimaSpec {
    SarimaSpec {
        y: vec![1., 2., 3., 4., 2., 3., 4., 5., 3., 4., 5., 6.],
        x: vec![],
        future_x: vec![],
        orders: vec![SarimaOrder {
            p: 0,
            d: 0,
            q: 0,
            seasonal_p: 0,
            seasonal_d: 1,
            seasonal_q: 0,
        }],
        differencing: None,
        period: 4,
        method: SarimaMethod::Exact,
        term: SarimaTerm::None,
        search: SarimaSearch::Grid,
        criterion: SarimaCriterion::Bic,
        horizon: 5,
        level: 0.95,
        fixed: Some(SarimaFixed {
            ar: vec![],
            ma: vec![],
            seasonal_ar: vec![],
            seasonal_ma: vec![],
            regression: vec![],
            constant: 0.,
            variance: 1.,
        }),
    }
}
fn request(spec: SarimaSpec) -> ReportSpec {
    ReportSpec {
        model: ReportModel::Sarima {
            spec: Box::new(spec),
            response: "y".into(),
        },
        options: None,
        scope: None,
    }
}

#[test]
fn seasonal_random_walk_bands_accumulate_shocks_at_the_seasonal_lag() {
    let mut spec = request(seasonal());
    let out = report(&spec).unwrap();
    assert_eq!(out.rows, [4, 5, 6, 7, 8, 9, 10, 11]);
    assert_eq!(out.terms, ["variance"]);
    assert_eq!(out.coefficient_band, ReportBand::Unavailable);
    assert_eq!(out.prediction_band, ReportBand::Prediction);
    assert_eq!(out.fitted.unwrap(), [1., 2., 3., 4., 2., 3., 4., 5.]);
    assert_eq!(out.residuals.unwrap(), [1.; 8]);
    close(out.predictions[0].lower.unwrap(), 1.040036015459947);
    close(out.predictions[3].upper.unwrap(), 7.959963984540053);
    close(out.predictions[4].estimate.unwrap(), 3.);
    close(
        out.predictions[4].std_error.unwrap(),
        std::f64::consts::SQRT_2,
    );
    spec.scope = Some(ReportOptions {
        simultaneous: Some(true),
        ..Default::default()
    });
    let simultaneous = report(&spec).unwrap();
    close(
        simultaneous.predictions[4].upper.unwrap(),
        6.642772735436898,
    );
}

#[test]
fn estimated_sarima_exposes_only_supported_slope_uncertainty() {
    let mut spec = seasonal();
    spec.orders[0].seasonal_d = 0;
    spec.fixed = None;
    spec.term = SarimaTerm::Intercept;
    spec.y = vec![2., 2., 5., 7., 8., 12.];
    spec.x = vec![vec![0.], vec![1.], vec![2.], vec![3.], vec![4.], vec![5.]];
    spec.horizon = 1;
    spec.future_x = vec![vec![6.]];
    let out = report(&request(spec)).unwrap();
    assert_eq!(out.terms, ["intercept", "x[1]"]);
    assert_eq!(out.coefficient_band, ReportBand::Confidence);
    assert!(out.coefficients[0].std_error.is_none());
    close(out.coefficients[1].estimate, 2.);
    close(out.coefficients[1].std_error.unwrap(), 0.1951800145897066);
    close(out.coefficients[1].lower.unwrap(), 1.617454200902173);
    close(out.predictions[0].estimate.unwrap(), 13.);
    close(out.predictions[0].upper.unwrap(), 14.60030389211844);
    close(out.log_likelihood.unwrap(), -7.297235874903548);
}
