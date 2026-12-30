//! Structural credit, coupon election and rating migration examples.

use crate::credit::migration::{
    GeneratorMatrix, MigrationSimulator, RatingPath, RatingPaths, RatingScale, project,
};
use crate::credit::pd::{MasterScale, PdCycleParams};
use crate::credit::{
    CreditState, CreditStateInput, DynamicRecoverySpec, EndogenousHazardSpec,
    EquityComparisonParams, MertonModel, MertonReportRequest, MertonReportSource,
    RatingFactorTable, SimulatedPaths, ToggleExerciseModel,
};
use finstack_quant_core::{
    Result,
    schema::{example, example_from_json},
};
use serde_json::{Value, json};

fn election_state() -> Result<CreditState> {
    CreditState::new(CreditStateInput::EquityComparison {
        asset_value: 100.0,
        debt: 60.0,
        cash_outflow: 3.0,
        pik_addition: 3.5,
    })
}

fn controls() -> EquityComparisonParams {
    // Zero volatility makes the paired decision deterministic in one step.
    EquityComparisonParams {
        paths: 1,
        steps: 1,
        horizon: 1.0,
        risk_free_rate: 0.03,
        asset_vol: 0.0,
        seed: 42,
        stream: 0,
        work_budget: 1,
    }
}

pub(super) fn credit_state() -> Result<Vec<Value>> {
    example(&election_state()?)
}

pub(super) fn dynamic_recovery_spec() -> Result<Vec<Value>> {
    example(&DynamicRecoverySpec::inverse_linear(0.4, 60.0)?)
}

pub(super) fn endogenous_hazard_spec() -> Result<Vec<Value>> {
    example(&EndogenousHazardSpec::power_law(0.02, 0.6, 2.0)?)
}

pub(super) fn equity_comparison_params() -> Result<Vec<Value>> {
    example(&controls())
}

pub(super) fn equity_decision() -> Result<Vec<Value>> {
    let model = ToggleExerciseModel::equity_comparison(controls())?;
    example(&model.compare_equity(&election_state()?)?)
}

pub(super) fn toggle_exercise_model() -> Result<Vec<Value>> {
    example(&ToggleExerciseModel::equity_comparison(controls())?)
}

fn firm() -> Result<MertonModel> {
    MertonModel::new(100.0, 0.25, 60.0, 0.03, None, None, None)
}

fn report_request() -> Result<MertonReportRequest> {
    Ok(MertonReportRequest {
        source: MertonReportSource::Model { model: firm()? },
        horizons: vec![1.0, 5.0],
        maturity: 5.0,
        recovery: 0.4,
    })
}

pub(super) fn merton_model() -> Result<Vec<Value>> {
    example(&firm()?)
}

pub(super) fn merton_report_request() -> Result<Vec<Value>> {
    example(&report_request()?)
}

pub(super) fn merton_report() -> Result<Vec<Value>> {
    use crate::credit::MertonReport;
    // Keep the published value exact across hosts with different math libraries.
    let value = serde_json::from_str::<MertonReport>(include_str!("published/merton_report.json"))
        .map_err(|e| finstack_quant_core::Error::Internal(format!("merton_report example: {e}")))?;
    example(&value)
}

pub(super) fn simulated_paths() -> Result<Vec<Value>> {
    example(&SimulatedPaths {
        times: vec![0.0, 0.5, 1.0],
        asset_values: vec![100.0, 105.0, 110.0, 100.0, 95.0, 90.0],
        num_paths: 2,
        num_steps: 2,
    })
}

fn scale() -> Result<RatingScale> {
    RatingScale::custom(vec!["B".into(), "D".into()], Some("D"))
}

fn generator() -> Result<GeneratorMatrix> {
    GeneratorMatrix::new(scale()?, &[-0.05, 0.05, 0.0, 0.0])
}

pub(super) fn migration_simulator() -> Result<Vec<Value>> {
    example(&MigrationSimulator::new(generator()?, 1.0)?)
}

pub(super) fn transition_matrix() -> Result<Vec<Value>> {
    example(&project(&generator()?, 1.0)?)
}

fn migration_path() -> Result<Value> {
    Ok(json!({
        "scale": scale()?,
        "transitions": [[0.0, 0], [0.75, 1]],
        "horizon": 1.0
    }))
}

pub(super) fn rating_path() -> Result<Vec<Value>> {
    example_from_json::<RatingPath>(migration_path()?)
}

pub(super) fn rating_paths() -> Result<Vec<Value>> {
    example_from_json::<RatingPaths>(json!({"paths": [migration_path()?]}))
}

pub(super) fn rating_factor_table() -> Result<Vec<Value>> {
    example(&RatingFactorTable::default_calibration()?)
}

pub(super) fn master_scale() -> Result<Vec<Value>> {
    example(&MasterScale::default_calibration()?)
}

pub(super) fn master_scale_result() -> Result<Vec<Value>> {
    example(&MasterScale::default_calibration()?.map_pd(0.0015)?)
}

pub(super) fn pd_cycle_params() -> Result<Vec<Value>> {
    example(&PdCycleParams {
        asset_correlation: 0.15,
        cycle_index: -1.0,
    })
}
