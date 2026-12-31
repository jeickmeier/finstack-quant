//! Calibration plans built in code, and the run that the benches time.
use finstack_quant_calibration::CalibrationConfig;
use finstack_quant_calibration::api::{
    engine,
    market_datum::MarketDatum,
    schema::{
        CalibrationEnvelope, CalibrationPlan, CalibrationResultEnvelope, CalibrationStep,
        StepParams,
    },
};
use finstack_quant_calibration::quotes::{MarketQuote, QuoteId};

/// Steps in running order. Each step reads the quote set of the same name.
pub(super) fn plan<const N: usize>(
    id: &str,
    steps: [(&str, Vec<MarketQuote>, StepParams); N],
) -> CalibrationEnvelope {
    let mut market_data = vec![];
    let mut quote_sets = vec![];
    let mut calibration_steps = vec![];
    for (name, quotes, params) in steps {
        let ids: Vec<_> = quotes.iter().map(|q| QuoteId::new(q.id())).collect();
        quote_sets.push((name.to_string(), ids));
        market_data.extend(quotes.into_iter().map(MarketDatum::from));
        calibration_steps.push(CalibrationStep {
            id: name.into(),
            quote_set: name.into(),
            params,
        });
    }
    let plan = CalibrationPlan {
        id: id.into(),
        description: None,
        quote_sets: quote_sets.into_iter().collect(),
        steps: calibration_steps,
        settings: CalibrationConfig::default(),
    };
    CalibrationEnvelope::new(plan, market_data, vec![])
}

/// Run a plan and require every step to fit, so that no failed solve is timed.
pub(super) fn calibrate(envelope: &CalibrationEnvelope) -> CalibrationResultEnvelope {
    let output = engine::calibrate(envelope).expect("calibration must execute");
    assert!(
        output.result.report.success,
        "calibration must fit: {:?}",
        output.result.report
    );
    assert_eq!(output.result.step_reports.len(), envelope.plan.steps.len());
    assert!(
        output
            .result
            .step_reports
            .values()
            .all(|report| report.success)
    );
    output
}
