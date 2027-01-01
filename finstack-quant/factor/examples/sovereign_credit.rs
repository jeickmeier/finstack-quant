//! Frozen five-year credit calibrations and two years of held-out observations.
//!
//! Run with `mise exec -- cargo run --locked -p finstack-quant-factor --example sovereign_credit`.
//! Source, parameter choices and independent estimates are recorded in
//! docs/decisions/financial/factor/sovereign-study.md.

use finstack_quant_factor::FactorCovarianceMatrix;
use finstack_quant_factor::credit::{
    FactorCovarianceForecast,
    calibration::{
        BetaShrinkage, BucketSizeThresholds, BucketWeighting, CorrelationRepairConfig,
        CovarianceStrategy, CreditCalibrationConfig, CreditCalibrationInputs, CreditCalibrator,
        GenericFactorSeries, HistoryPanel, IssuerTagPanel, PanelFrequency, PanelSpace,
        VolModelChoice,
    },
    decomposition::{PeriodDecomposition, decompose_levels, decompose_period},
    hierarchy::{CreditFactorModel, CreditHierarchySpec, HierarchyDimension, IssuerBetaPolicy},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::error::Error;
use std::io::{Write, stdout};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observations {
    history_panel: HistoryPanel,
    issuer_tags: IssuerTagPanel,
    generic_factor: GenericFactorSeries,
}

#[derive(Serialize)]
struct Run {
    model: CreditFactorModel,
    monthly: FactorCovarianceMatrix,
    quarter: FactorCovarianceMatrix,
    changes: Vec<PeriodDecomposition>,
}

fn configurations() -> Vec<(String, CreditCalibrationConfig)> {
    let base = CreditCalibrationConfig {
        policy: IssuerBetaPolicy::Dynamic {
            min_history: 60,
            overrides: BTreeMap::new(),
        },
        allow_unit_beta_proxy: false,
        min_residual_peers: None,
        allow_global_residual_proxy: false,
        hierarchy: CreditHierarchySpec {
            levels: vec![
                HierarchyDimension::Region,
                HierarchyDimension::Custom("cohort".into()),
            ],
        },
        min_bucket_size_per_level: BucketSizeThresholds {
            per_level: vec![2, 2],
        },
        vol_model: VolModelChoice::Sample,
        covariance_strategy: CovarianceStrategy::FullSampleRepaired,
        beta_shrinkage: BetaShrinkage::None,
        use_returns_or_levels: PanelSpace::Returns,
        panel_frequency: PanelFrequency::Monthly,
        daily_calendar: None,
        bucket_weighting: BucketWeighting::Equal,
        correlation_repair: CorrelationRepairConfig {
            max_iter: 200,
            tol: 1e-10,
            max_distance: 0.25,
        },
    };
    let mut reversed = base.clone();
    reversed.hierarchy.levels.reverse();
    let mut peer = base.clone();
    peer.allow_unit_beta_proxy = true;
    peer.min_residual_peers = Some(2);
    peer.min_bucket_size_per_level.per_level = vec![2, 1];
    let mut global = peer.clone();
    global.min_residual_peers = Some(8);
    global.allow_global_residual_proxy = true;
    let mut unit = base.clone();
    unit.policy = IssuerBetaPolicy::GloballyOff;
    // Only use marginal variances in this loading sensitivity experiment.
    unit.covariance_strategy = CovarianceStrategy::Diagonal;
    let mut shrink = base.clone();
    shrink.beta_shrinkage = BetaShrinkage::TowardOne { alpha: 0.5 };
    let mut near_one = base.clone();
    near_one.vol_model = VolModelChoice::Ewma {
        lambda: 0.999_999_999_999_999_9,
    };
    let mut diagonal = base.clone();
    diagonal.covariance_strategy = CovarianceStrategy::Diagonal;
    let mut ridge = base.clone();
    ridge.covariance_strategy = CovarianceStrategy::Ridge { alpha: 4.0 };
    let mut ledoit = base.clone();
    ledoit.covariance_strategy = CovarianceStrategy::LedoitWolf;
    let mut cases = vec![("unit".to_owned(), unit)];
    for (label, config) in [
        ("sample", base),
        ("diagonal", diagonal),
        ("ridge", ridge),
        ("ledoit", ledoit),
        ("near_one", near_one),
    ] {
        let mut single = config.clone();
        single.hierarchy.levels.truncate(1);
        single.min_bucket_size_per_level.per_level = vec![2];
        cases.push((label.to_owned(), config));
        cases.push((format!("region_{label}"), single));
    }
    for (label, config) in [
        ("reverse", reversed),
        ("peer", peer),
        ("global", global),
        ("shrink", shrink),
    ] {
        let mut marginal = config.clone();
        marginal.covariance_strategy = CovarianceStrategy::Diagonal;
        cases.push((label.to_owned(), config));
        cases.push((format!("diagonal_{label}"), marginal));
    }
    cases
}

impl Observations {
    fn training(&self, anchor: usize) -> Result<CreditCalibrationInputs, Box<dyn Error>> {
        let window = anchor - 60..=anchor;
        let mut panel = self.history_panel.clone();
        panel.dates = panel.dates[window.clone()].to_vec();
        for observations in panel.spreads.values_mut() {
            *observations = observations[window.clone()].to_vec();
        }
        let mut generic = self.generic_factor.clone();
        generic.values = generic.values[window].to_vec();
        Ok(CreditCalibrationInputs::from_panel(
            panel,
            self.issuer_tags.clone(),
            generic,
            BTreeMap::new(),
        )?)
    }
}

fn evaluate(
    observations: &Observations,
    inputs: CreditCalibrationInputs,
    anchor: usize,
    config: CreditCalibrationConfig,
) -> Result<Run, Box<dyn Error>> {
    let model = CreditCalibrator::new(config).calibrate(inputs)?;
    let forecast = FactorCovarianceForecast::new(&model);
    let snapshot = |t: usize| -> Result<_, Box<dyn Error>> {
        let observed = observations
            .history_panel
            .spreads
            .iter()
            .map(|(id, series)| {
                series[t]
                    .map(|value| (id.clone(), value))
                    .ok_or("missing spread")
            })
            .collect::<Result<BTreeMap<_, _>, _>>()?;
        Ok(decompose_levels(
            &model,
            &observed,
            observations.generic_factor.values[t],
            observations.history_panel.dates[t],
            None,
        )?)
    };
    let mut previous = snapshot(anchor)?;
    let mut changes = Vec::new();
    for month in anchor + 1..=anchor + 24 {
        let current = snapshot(month)?;
        changes.push(decompose_period(&previous, &current)?);
        previous = current;
    }
    let quarter = forecast.covariance_at(0.25)?;
    let monthly = forecast.covariance_at(0.083_333_333_333_333_33)?;
    Ok(Run {
        model,
        monthly,
        quarter,
        changes,
    })
}

fn main() -> Result<(), Box<dyn Error>> {
    let observations: Observations =
        serde_json::from_str(include_str!("data/sovereign_spreads.json"))?;
    let mut out = stdout().lock();
    for anchor in [60, 84, 108] {
        let inputs = observations.training(anchor)?;
        for (case, config) in configurations() {
            // Retain rejected cases in the study, including any failure when
            // scaling a near-singular covariance. Never retry a different fit.
            let result = evaluate(&observations, inputs.clone(), anchor, config)
                .map_err(|err| err.to_string());
            serde_json::to_writer(&mut out, &(inputs.as_of, case, result))?;
            writeln!(out)?;
        }
    }
    Ok(())
}
