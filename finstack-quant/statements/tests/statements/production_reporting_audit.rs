//! Production regressions for forecast anchoring and financial checks.
use finstack_quant_core::dates::PeriodId;
use finstack_quant_statements::checks::CheckSuiteSpec;
use finstack_quant_statements::{
    builder::ModelBuilder,
    evaluator::Evaluator,
    types::{AmountOrScalar, ForecastSpec, SeasonalMode},
};
use serde_json::json;

#[test]
fn leading_explicit_forecasts_preserve_run_anchor_and_seasonal_phase() {
    // The recurrence starts from 80. The seasonal series repeats the same four slots.
    for (forecast, levels) in [
        (ForecastSpec::growth(0.1), [88., 96.8, 106.48]),
        (
            ForecastSpec::seasonal(
                vec![100., 60., 120., 80., 100., 60., 120., 80.],
                4,
                SeasonalMode::Additive,
            ),
            [100., 60., 120.],
        ),
    ] {
        let q1 = PeriodId::quarter(2025, 1).unwrap();
        let q2 = PeriodId::quarter(2025, 2).unwrap();
        let forecast_model = |observations: &[(PeriodId, f64)]| {
            let mut builder = ModelBuilder::new("forecast");
            builder.periods("2025Q1..Q4", Some("2025Q1")).unwrap();
            builder.value_scalar("revenue", observations);
            builder.forecast("revenue", forecast.clone());
            builder.build().unwrap()
        };
        let baseline = forecast_model(&[(q1, 80.)]);
        let overridden = forecast_model(&[(q1, 80.), (q2, 999.)]);
        let regular = Evaluator::new().evaluate(&baseline).unwrap();
        let explicit = Evaluator::new().evaluate(&overridden).unwrap();
        assert_eq!(explicit.get("revenue", &q2), Some(999.));
        for (q, expected) in [2, 3, 4].into_iter().zip(levels) {
            let period = PeriodId::quarter(2025, q).unwrap();
            assert!((regular.get("revenue", &period).unwrap() - expected).abs() < 1e-12);
            if q != 2 {
                assert!((explicit.get("revenue", &period).unwrap() - expected).abs() < 1e-12);
            }
        }
    }
}

#[test]
fn formula_tolerance_is_residual_acceptance_and_no_tolerance_is_predicate() {
    let periods: Vec<_> = (1..=4)
        .map(|q| PeriodId::quarter(2025, q).unwrap())
        .collect();
    let values: Vec<_> = periods
        .iter()
        .copied()
        .zip([0., 0.1, -0.1, 0.2].map(AmountOrScalar::scalar))
        .collect();
    let model = {
        let mut model_builder = ModelBuilder::new("residual");
        model_builder.periods("2025Q1..Q4", None).unwrap();
        model_builder.value("residual", &values);
        model_builder.build().unwrap()
    };
    let results = Evaluator::new().evaluate(&model).unwrap();
    for (formula, mode, tolerance) in [
        ("residual", "residual", Some(0.1)),
        ("residual <= 0.1", "predicate", None),
    ] {
        let suite:CheckSuiteSpec=serde_json::from_value(json!({"name":"residual", "formula_checks":[{"id":"r","name":"residual","category":"accounting_identity","severity":"error","mode":mode,"scope":"all_periods","formula":formula,"message_template":"bad {period}","tolerance":tolerance}]})).unwrap();
        let report = suite.resolve().unwrap().run(&model, &results).unwrap();
        assert_eq!(report.results[0].findings.len(), 1);
        assert_eq!(report.results[0].findings[0].period, Some(periods[3]));
    }
}

#[test]
fn retained_earnings_uses_signed_dividend_change() {
    let ps: Vec<_> = (1..=4)
        .map(|q| PeriodId::quarter(2025, q).unwrap())
        .collect();
    let mut builder = {
        let mut model_builder = ModelBuilder::new("signed-div");
        model_builder.periods("2025Q1..Q4", None).unwrap();
        model_builder
    };
    for (node, values) in [
        ("income", [100.; 4]),
        ("re", [1000., 1080., 1160., 1240.]),
        ("div", [-20.; 4]),
    ] {
        let values: Vec<_> = ps
            .iter()
            .copied()
            .zip(values.map(AmountOrScalar::scalar))
            .collect();
        builder.value(node, &values);
    }
    let model = builder.build().unwrap();
    let suite:CheckSuiteSpec=serde_json::from_value(json!({"name":"signed", "builtin_checks":[{"type":"retained_earnings_reconciliation","retained_earnings_node":"re","net_income_node":"income","opening_balance":{"date":"2025-01-01","value":920.0},"dividends_node":"div","dividends_sign_convention":"inflow_positive"}]})).unwrap();
    let results = Evaluator::new().evaluate(&model).unwrap();
    let report = suite.resolve().unwrap().run(&model, &results).unwrap();
    assert_eq!(report.results.len(), 1);
    let check = &report.results[0];
    assert_eq!(check.check_id, "retained_earnings_reconciliation");
    assert!(check.passed());
    assert!(check.findings.is_empty());
    assert_eq!(check.evaluated, 4);
    assert_eq!(check.comparisons.len(), 4);
    // Opening 920. Each quarter retains 80 of 100 net income after the signed dividend.
    for ((entry, period), close) in check
        .comparisons
        .iter()
        .zip(ps)
        .zip([1000., 1080., 1160., 1240.])
    {
        assert_eq!(results.get("div", &period), Some(-20.));
        assert_eq!(entry.period, Some(period));
        assert_eq!(entry.actual.value(), close);
        assert_eq!(entry.expected.value(), close);
    }
}
