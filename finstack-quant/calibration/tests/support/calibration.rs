use finstack_quant_calibration::api::engine;
use finstack_quant_calibration::api::schema::{
    CalibrationEnvelope, CalibrationPlan, CalibrationStep, StepParams,
};
use finstack_quant_calibration::quotes::MarketQuote;
use finstack_quant_calibration::{CalibrationConfig, CalibrationReport};
use finstack_quant_core::Result;
use finstack_quant_core::market_data::context::{MarketContext, MarketContextState};

#[path = "market.rs"]
mod market;

pub(crate) use market::{
    FWD_RATE_ABS_TOL, STANDARD_NOTIONAL, extend_market_data, quote_set_ids, split_market_context,
    split_market_context_state,
};

/// Execute a single calibration step for tests/benchmarks without engaging the full plan engine.
pub fn execute_step(
    params: &StepParams,
    quotes: &[MarketQuote],
    context: &MarketContext,
    global_config: &CalibrationConfig,
) -> Result<(MarketContext, CalibrationReport)> {
    let (prior, mut data) = split_market_context_state(MarketContextState::try_from(context)?);

    let ids = quote_set_ids(quotes);
    extend_market_data(&mut data, quotes);

    let mut quote_sets = finstack_quant_core::FxHashMap::default();
    quote_sets.insert("default".to_string(), ids);

    let plan = CalibrationPlan {
        id: "test-plan".to_string(),
        description: None,
        quote_sets: quote_sets.into_iter().collect(),
        steps: vec![CalibrationStep {
            id: "step-0".to_string(),
            quote_set: "default".to_string(),
            params: params.clone(),
        }],
        settings: global_config.clone(),
    };

    let envelope = CalibrationEnvelope {
        schema_url: None,
        schema: finstack_quant_calibration::api::schema::CalibrationSchema::CURRENT,
        plan,
        market_data: data,
        prior_market: prior,
    };

    let result = engine::calibrate(&envelope)?;
    let market = MarketContext::try_from(result.result.final_market)?;
    Ok((market, result.result.report))
}
