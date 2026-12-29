//! Canonical request surfaces for simplified ECL staging and calculation.

use finstack_quant_core::{Error, Result, wire::DecimalWire};
use serde::{Deserialize, Serialize};

use super::cecl::{CeclConfig, CeclEngine, CeclMethodology, CeclResult};
use super::engine::{EclConfig, MacroScenario, WeightedEclResult, measure_weighted};
use super::staging::{StageResult, StagingConfig, classify_stage_with_pds};
use super::types::{Exposure, PdTermStructure, RawPdCurve, Stage};

const SCENARIO_RATING: &str = "scenario";

/// Classify a fully specified exposure from directly supplied lifetime PDs.
///
/// This is the staging entry point for hosts that hold a single current and
/// origination lifetime PD per exposure instead of a rating-keyed PD term
/// structure. Every field of `exposure` participates in the waterfall (days
/// past due, qualitative flags, rating labels for the downgrade-notch test,
/// previous stage and performing periods for curing), so the complete
/// [`StagingConfig`] is reachable. When the exposure carries no rating labels
/// the PD-delta test still runs against the two supplied PDs.
///
/// # Arguments
///
/// * `exposure` - Credit exposure whose DPD, qualitative flags, rating labels
///   and cure state drive the staging waterfall. Its `ead`, `lgd` and `eir`
///   are not read by staging.
/// * `current_pd` - Current remaining-lifetime probability of default as a
///   decimal in `[0, 1]`, measured from the reporting date.
/// * `origination_pd` - Initial-recognition expected PD for that same remaining
///   window, conditional on survival to the reporting date, as a decimal in
///   `[0, 1]`. For original cumulative curve `F`, age `a`, and remaining horizon
///   `h`, supply `(F(a + h) - F(a)) / (1 - F(a))`.
/// * `config` - Staging policy thresholds, backstops and curing rules.
///
/// # Returns
///
/// The assigned IFRS 9 stage with its ordered trigger audit trail.
///
/// # Errors
///
/// Rejects non-finite or out-of-range PDs, maturity and policy thresholds,
/// unordered DPD backstops, or an unrepresentable relative PD ratio when that
/// trigger applies. With the notch trigger enabled and no other SICR trigger
/// active, also rejects a lone rating or a rating absent from the scale.
/// With zero `origination_pd`, the relative test is inapplicable and the
/// absolute PD increase is still tested.
/// Current and origination PDs remain separate even when rating labels match.
pub fn classify_stage(
    exposure: &Exposure,
    current_pd: f64,
    origination_pd: f64,
    config: &StagingConfig,
) -> Result<StageResult> {
    if !(0.0..=1.0).contains(&current_pd) || !(0.0..=1.0).contains(&origination_pd) {
        return Err(Error::Validation(
            "Staging PDs must be finite probabilities in [0, 1]".into(),
        ));
    }
    classify_stage_with_pds(exposure, config, || Ok(Some((origination_pd, current_pd))))
}

/// Exact scenario weight, cumulative marginal evidence and scenario-specific LGD.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EclScenario {
    /// Nonempty scenario identifier, distinct within one scenario set.
    pub id: String,
    /// Exact decimal probability in [0, 1]; the admitted set sums to one.
    pub weight: DecimalWire,
    /// Ordered year and cumulative PD observations from valuation.
    /// Omit when the scenario evidence is missing. An explicitly present
    /// schedule must cover the measurement horizon.
    pub pd_schedule: Option<Vec<(f64, f64)>>,
    /// Elected nonnegative loss fraction in [0, 1] for this scenario.
    pub lgd_override: Option<f64>,
}

/// Compute probability-weighted ECL for an exposure from cumulative-PD schedules.
///
/// This is the canonical measurement entry point for hosts that hold one
/// cumulative-PD schedule per macro scenario.
///
/// The exposure's own `ead`, `undrawn`, `ccf`, `lgd`, `eir`,
/// `remaining_maturity_years` and `ead_schedule` drive the calculation, so the
/// priced exposure at default is `ead + undrawn * ccf` exactly as in the full
/// engine. Positive scenarios carry their own PD schedules and LGD
/// elections. An absent positive schedule leaves the aggregate unavailable
/// while retaining priced entries. Zero-probability cases are identified
/// without requesting their PD curves.
///
/// # Arguments
///
/// * `exposure` - Validated credit exposure supplying EAD (drawn plus
///   `undrawn * ccf`), LGD, EIR, remaining maturity and any EAD schedule.
/// * `stage` - Assigned IFRS 9 stage selecting the 12-month, lifetime or
///   credit-impaired horizon.
/// * `scenarios` - Uniquely named scenario evidence with exact decimal
///   weights summing to one. Positive schedules use strictly ordered
///   `(time_years, cumulative_pd)` knots starting at (0, 0) and cover the
///   applicable horizon. LGD is an optional scenario loss fraction in [0, 1].
/// * `config` - Integration bucket width (years, `0.25` = quarterly) and LGD
///   methodology: point-in-time (the exposure or scenario LGD), a
///   through-the-cycle `ttc_lgd` pin, or a `downturn_lgd` stress layered on
///   the base LGD. [`EclConfig::default`] is the canonical policy.
///
/// # Returns
///
/// The probability-weighted ECL with its per-scenario bucket audit trail.
///
/// # Errors
///
/// Returns an error when `scenarios` is empty, the weights do not sum to
/// `1.0`, a schedule violates the cumulative-PD invariants, `config` fails
/// [`EclConfig::validate`], a through-the-cycle config meets a scenario
/// `lgd_override`, or the exposure fails validation.
pub fn compute_ecl_weighted(
    exposure: &Exposure,
    stage: Stage,
    scenarios: &[EclScenario],
    config: &EclConfig,
) -> Result<WeightedEclResult> {
    if scenarios.is_empty() {
        return Err(Error::Validation(
            "At least one scenario is required for weighted ECL".to_string(),
        ));
    }

    let macro_scenarios = scenarios
        .iter()
        .map(|scenario| MacroScenario {
            id: scenario.id.clone(),
            weight: scenario.weight,
            lgd_override: scenario.lgd_override,
        })
        .collect::<Vec<_>>();
    super::engine::validate_scenario_weights(&macro_scenarios)?;
    config.validate()?;

    let mut priced = exposure.clone();
    priced.current_rating = Some(SCENARIO_RATING.to_string());
    priced.origination_rating = Some(SCENARIO_RATING.to_string());

    let required_horizon = match stage {
        Stage::Stage1 => exposure.remaining_maturity_years.min(1.0),
        Stage::Stage2 => exposure.remaining_maturity_years,
        Stage::Stage3 => return Err(Error::Validation(
            "Stage 3 requires dated carrying and recovery evidence through compute_impaired_ecl"
                .into(),
        )),
    };
    let curves = scenarios
        .iter()
        .map(|scenario| {
            if scenario.weight.0.is_zero() {
                return Ok(None);
            }
            let Some(schedule) = &scenario.pd_schedule else {
                return Ok(None);
            };
            if schedule.first() != Some(&(0.0, 0.0)) {
                return Err(Error::Validation(format!(
                    "Scenario '{}' PD schedule must start at (0, 0)",
                    scenario.id
                )));
            }
            let curve = RawPdCurve::new(SCENARIO_RATING, schedule.clone())?;
            if !curve
                .knots
                .last()
                .is_some_and(|(years, _)| *years >= required_horizon)
            {
                return Err(Error::Validation(format!(
                    "Scenario '{}' PD schedule must cover {required_horizon} years",
                    scenario.id
                )));
            }
            Ok(Some(PdTermStructure::Curve(curve)))
        })
        .collect::<Result<Vec<_>>>()?;
    let sources = macro_scenarios
        .iter()
        .zip(&curves)
        .map(|(scenario, curve)| (scenario, curve.as_ref()))
        .collect::<Vec<_>>();
    measure_weighted(&priced, stage, &sources, config)
}

/// Compute ECL for an exposure from a single cumulative-PD schedule.
///
/// Equivalent to [`compute_ecl_weighted`] with one scenario of weight `1.0`;
/// the result carries a one-entry scenario breakdown.
///
/// # Arguments
///
/// * `exposure` - Validated credit exposure supplying EAD (drawn plus
///   `undrawn * ccf`), LGD, EIR, remaining maturity and any EAD schedule.
/// * `stage` - Assigned IFRS 9 stage selecting the 12-month, lifetime or
///   credit-impaired horizon; classify first with [`classify_stage`].
/// * `pd_schedule` - `(time_years, cumulative_pd)` knots ascending in time and
///   non-decreasing in PD; a `(0, 0)` knot is inserted when absent.
/// * `config` - Integration bucket width and LGD methodology, as for
///   [`compute_ecl_weighted`]; [`EclConfig::default`] is the canonical policy.
///
/// # Returns
///
/// The ECL with a single-scenario bucket audit trail.
///
/// # Errors
///
/// Returns an error when the schedule violates the cumulative-PD invariants,
/// `config` fails [`EclConfig::validate`], or the exposure fails validation.
pub fn compute_ecl(
    exposure: &Exposure,
    stage: Stage,
    pd_schedule: Vec<(f64, f64)>,
    config: &EclConfig,
) -> Result<WeightedEclResult> {
    compute_ecl_weighted(
        exposure,
        stage,
        &[EclScenario {
            id: "base".to_owned(),
            weight: DecimalWire(rust_decimal::Decimal::ONE),
            pd_schedule: Some(RawPdCurve::anchor_knots(pd_schedule)),
            lgd_override: None,
        }],
        config,
    )
}

/// Compute US GAAP CECL (ASC 326) lifetime expected credit loss for an exposure.
///
/// This is the host entry point to [`CeclEngine`]. Each positive-weight
/// scenario supplies a cumulative-PD schedule for the reasonable-and-supportable
/// forecast period; beyond `config.forecast_horizon_years` the engine reverts
/// to `config.historical_annual_pd` immediately or linearly, as elected.
/// The `Warm` methodology applies `config.warm_annual_loss_rate` to the
/// exposure's EAD-years and reads no scenario.
///
/// Credit-impaired exposures (days past due at or above
/// `config.impaired_dpd_threshold`, or default-evidence flags when enabled)
/// are measured as `EAD - (1 - LGD) * EAD * DF(time_to_recovery)`. A scenario
/// `lgd_override` replaces the exposure LGD for that scenario.
///
/// # Arguments
///
/// * `exposure` - Validated credit exposure supplying EAD (the drawn `ead`
///   or `ead_schedule` balance plus `undrawn * ccf`), LGD, EIR (annual decimal, used to
///   discount losses when `config.discount_expected_losses`), remaining
///   maturity (the lifetime horizon in years), days past due and
///   qualitative flags.
/// * `scenarios` - Uniquely named macro scenarios with exact decimal weights
///   summing to one. Every positive-weight scenario must carry a
///   `(time_years, cumulative_pd)` schedule starting at (0, 0) that covers
///   `min(remaining_maturity_years, forecast_horizon_years)`; PDs past the
///   last knot are flat. Zero-weight scenarios are validated for identity
///   only and their schedules are not read. Ignored, and may be empty, under
///   the `Warm` methodology.
/// * `config` - CECL policy: bucket width, forecast horizon, reversion
///   method, historical annual PD, impairment thresholds, discounting switch
///   and methodology. [`CeclConfig::default`] is the canonical policy.
///
/// # Returns
///
/// The probability-weighted lifetime allowance, horizon and methodology.
///
/// # Errors
///
/// Returns an error when `config` fails [`CeclConfig::validate`], the PD/LGD/EAD
/// methodology has no scenarios or invalid weights, a positive-weight
/// scenario lacks a schedule or its schedule is invalid or too short, or the
/// exposure fails validation or is credit-impaired under the WARM policy.
pub fn compute_cecl(
    exposure: &Exposure,
    scenarios: &[EclScenario],
    config: &CeclConfig,
) -> Result<CeclResult> {
    config.validate()?;
    let mut priced = exposure.clone();
    priced.current_rating = Some(SCENARIO_RATING.to_string());
    priced.origination_rating = Some(SCENARIO_RATING.to_string());
    if config.methodology == CeclMethodology::Warm {
        return CeclEngine::new(config.clone(), Vec::new())?.compute_cecl(&priced);
    }

    let macro_scenarios = scenarios
        .iter()
        .map(|scenario| MacroScenario {
            id: scenario.id.clone(),
            weight: scenario.weight,
            lgd_override: scenario.lgd_override,
        })
        .collect::<Vec<_>>();
    super::engine::validate_scenario_weights(&macro_scenarios)?;
    let required_horizon = exposure
        .remaining_maturity_years
        .min(config.forecast_horizon_years);
    let mut sources = Vec::with_capacity(scenarios.len());
    for (scenario, macro_scenario) in scenarios.iter().zip(&macro_scenarios) {
        if scenario.weight.0.is_zero() {
            continue;
        }
        let Some(schedule) = &scenario.pd_schedule else {
            return Err(Error::Validation(format!(
                "CECL scenario '{}' has a positive weight but no PD schedule",
                scenario.id
            )));
        };
        if schedule.first() != Some(&(0.0, 0.0)) {
            return Err(Error::Validation(format!(
                "Scenario '{}' PD schedule must start at (0, 0)",
                scenario.id
            )));
        }
        let curve = RawPdCurve::new(SCENARIO_RATING, schedule.clone())?;
        if !curve
            .knots
            .last()
            .is_some_and(|(years, _)| *years >= required_horizon)
        {
            return Err(Error::Validation(format!(
                "Scenario '{}' PD schedule must cover {required_horizon} years",
                scenario.id
            )));
        }
        sources.push((macro_scenario, PdTermStructure::Curve(curve)));
    }
    let sources = sources
        .iter()
        .map(|(scenario, curve)| (*scenario, curve))
        .collect::<Vec<_>>();
    CeclEngine::new(config.clone(), sources)?.compute_cecl(&priced)
}

#[cfg(test)]
mod tests {
    use super::super::types::QualitativeFlags;
    use super::*;
    use crate::analysis::StagingTrigger;

    #[test]
    fn exact_named_ecl_scenarios_preserve_joint_loss_and_missing_evidence() {
        let exposure = Exposure {
            id: "secured".into(),
            currency: finstack_quant_core::currency::Currency::USD,
            segments: vec![],
            ead: 100.0,
            eir: 0.0,
            remaining_maturity_years: 2.0,
            lgd: 0.35,
            days_past_due: 0,
            current_rating: None,
            origination_rating: None,
            qualitative_flags: QualitativeFlags::default(),
            consecutive_performing_periods: 0,
            previous_stage: None,
            ead_schedule: None,
            undrawn: 0.0,
            ccf: Some(0.0),
        };
        let mut scenarios = [
            EclScenario {
                id: "base".into(),
                weight: DecimalWire("0.75".parse().unwrap()),
                pd_schedule: Some(vec![(0.0, 0.0), (2.0, 0.04)]),
                lgd_override: Some(0.25),
            },
            EclScenario {
                id: "downturn".into(),
                weight: DecimalWire("0.25".parse().unwrap()),
                pd_schedule: Some(vec![(0.0, 0.0), (2.0, 0.16)]),
                lgd_override: Some(0.75),
            },
            EclScenario {
                id: "excluded".into(),
                weight: DecimalWire(rust_decimal::Decimal::ZERO),
                pd_schedule: Some(vec![(0.0, f64::NAN)]),
                lgd_override: None,
            },
        ];
        let complete =
            compute_ecl_weighted(&exposure, Stage::Stage2, &scenarios, &EclConfig::default())
                .unwrap();
        assert!((complete.ecl.unwrap() - 3.75).abs() < 1.0e-12);
        assert!(matches!(
            complete.scenario_breakdown[2].measurement,
            super::super::engine::EclScenarioMeasurement::ZeroWeight
        ));

        scenarios[1].pd_schedule = None;
        let partial =
            compute_ecl_weighted(&exposure, Stage::Stage2, &scenarios, &EclConfig::default())
                .unwrap();
        assert_eq!(partial.ecl, None);
        assert!(matches!(
            partial.scenario_breakdown[0].measurement,
            super::super::engine::EclScenarioMeasurement::Measured { .. }
        ));
        assert!(matches!(
            partial.scenario_breakdown[1].measurement,
            super::super::engine::EclScenarioMeasurement::Unavailable { .. }
        ));

        scenarios[1].weight = DecimalWire("0.2500000000000000000000000001".parse().unwrap());
        assert!(
            compute_ecl_weighted(&exposure, Stage::Stage2, &scenarios, &EclConfig::default())
                .is_err()
        );
    }

    #[test]
    fn classify_stage_reaches_qualitative_and_rating_triggers() {
        let mut exposure = Exposure {
            id: "loan".to_string(),
            currency: finstack_quant_core::currency::Currency::USD,
            segments: vec![],
            ead: 100.0,
            eir: 0.05,
            remaining_maturity_years: 5.0,
            lgd: 0.4,
            days_past_due: 0,
            current_rating: Some("BB".to_string()),
            origination_rating: Some("A".to_string()),
            qualitative_flags: QualitativeFlags::default(),
            consecutive_performing_periods: 0,
            previous_stage: None,
            ead_schedule: None,
            undrawn: 0.0,
            ccf: Some(0.75),
        };
        let config = StagingConfig {
            rating_downgrade_notches: 2,
            ..StagingConfig::default()
        };
        let result = classify_stage(&exposure, 0.02, 0.02, &config).unwrap();
        assert_eq!(result.stage, Stage::Stage2);
        assert!(matches!(
            result.triggers.first(),
            Some(StagingTrigger::RatingDowngrade { .. })
        ));

        exposure.current_rating = None;
        exposure.origination_rating = None;
        exposure.qualitative_flags.watchlist = true;
        let result = classify_stage(&exposure, 0.02, 0.02, &StagingConfig::default()).unwrap();
        assert_eq!(result.stage, Stage::Stage2);
        assert!(
            result
                .triggers
                .iter()
                .any(|t| matches!(t, StagingTrigger::Qualitative { .. }))
        );

        exposure.qualitative_flags.watchlist = false;
        let result = classify_stage(&exposure, 0.03, 0.015, &StagingConfig::default()).unwrap();
        assert!(matches!(
            result.triggers.first(),
            Some(StagingTrigger::PdDeltaAbsolute { .. })
        ));
    }

    #[test]
    fn compute_ecl_weighted_prices_undrawn_commitment() {
        let base = Exposure {
            id: "revolver".to_string(),
            currency: finstack_quant_core::currency::Currency::USD,
            segments: vec![],
            ead: 100.0,
            eir: 0.0,
            remaining_maturity_years: 2.0,
            lgd: 0.4,
            days_past_due: 0,
            current_rating: Some("BBB".to_string()),
            origination_rating: Some("BBB".to_string()),
            qualitative_flags: QualitativeFlags::default(),
            consecutive_performing_periods: 0,
            previous_stage: None,
            ead_schedule: None,
            undrawn: 0.0,
            ccf: Some(0.75),
        };
        let scenarios = [EclScenario {
            id: "only".into(),
            weight: DecimalWire(rust_decimal::Decimal::ONE),
            pd_schedule: Some(vec![(0.0, 0.0), (1.0, 0.1), (2.0, 0.2)]),
            lgd_override: None,
        }];
        let drawn_only =
            compute_ecl_weighted(&base, Stage::Stage2, &scenarios, &EclConfig::default()).unwrap();

        let revolver = Exposure {
            undrawn: 100.0,
            ccf: Some(0.5),
            ..base
        };
        let priced =
            compute_ecl_weighted(&revolver, Stage::Stage2, &scenarios, &EclConfig::default())
                .unwrap();
        // Lifetime default risk 20%, 40% LGD on EAD 100 or 150.
        assert!((drawn_only.ecl.unwrap() - 8.0).abs() < 1e-9);
        assert!((priced.ecl.unwrap() - 12.0).abs() < 1e-9);
        assert_eq!(priced.scenario_breakdown.len(), 1);

        let single = compute_ecl(
            &revolver,
            Stage::Stage2,
            scenarios[0].pd_schedule.clone().unwrap(),
            &EclConfig::default(),
        )
        .unwrap();
        assert_eq!(single.ecl, priced.ecl);
        assert_eq!(single.scenario_breakdown.len(), 1);
    }

    fn host_fixture() -> Exposure {
        Exposure {
            id: "host".into(),
            currency: finstack_quant_core::currency::Currency::USD,
            segments: vec![],
            ead: 100.0,
            eir: 0.0,
            remaining_maturity_years: 2.0,
            lgd: 0.4,
            days_past_due: 0,
            current_rating: None,
            origination_rating: None,
            qualitative_flags: QualitativeFlags::default(),
            consecutive_performing_periods: 0,
            previous_stage: None,
            ead_schedule: None,
            undrawn: 0.0,
            ccf: Some(0.0),
        }
    }

    /// Golden values pinned identically by the Python and WASM host tests.
    #[test]
    fn compute_ecl_applies_the_configured_lgd_methodology() {
        let exposure = host_fixture();
        let schedule = vec![(0.0, 0.0), (2.0, 0.2)];
        let pit = compute_ecl(
            &exposure,
            Stage::Stage2,
            schedule.clone(),
            &EclConfig::default(),
        )
        .unwrap();
        assert!((pit.ecl.unwrap() - 8.0).abs() < 1e-12);

        let ttc: EclConfig = serde_json::from_str(
            r#"{"bucket_width_years": 0.25, "lgd_type": "through_the_cycle", "ttc_lgd": 0.5}"#,
        )
        .unwrap();
        let pinned = compute_ecl(&exposure, Stage::Stage2, schedule.clone(), &ttc).unwrap();
        assert!((pinned.ecl.unwrap() - 10.0).abs() < 1e-12);

        let overridden = [EclScenario {
            id: "base".into(),
            weight: DecimalWire(rust_decimal::Decimal::ONE),
            pd_schedule: Some(schedule.clone()),
            lgd_override: Some(0.3),
        }];
        assert!(compute_ecl_weighted(&exposure, Stage::Stage2, &overridden, &ttc).is_err());

        let downturn: EclConfig = serde_json::from_str(
            r#"{"bucket_width_years": 0.25, "lgd_type": "downturn", "downturn_lgd": {"method": {"regulatory_floor": {"add_on": 0.1, "floor": 0.0}}}}"#,
        )
        .unwrap();
        let stressed = compute_ecl(&exposure, Stage::Stage2, schedule.clone(), &downturn).unwrap();
        assert!((stressed.ecl.unwrap() - 10.0).abs() < 1e-12);

        let missing: EclConfig =
            serde_json::from_str(r#"{"bucket_width_years": 0.25, "lgd_type": "downturn"}"#)
                .unwrap();
        assert!(compute_ecl(&exposure, Stage::Stage2, schedule, &missing).is_err());
        assert!(serde_json::from_str::<EclConfig>(r#"{"lgd_type": "point_in_time"}"#).is_err());
    }

    /// Golden values pinned identically by the Python and WASM host tests.
    #[test]
    fn compute_cecl_matches_the_engine_and_rejects_missing_evidence() {
        let exposure = host_fixture();
        let scenarios = [
            EclScenario {
                id: "base".into(),
                weight: DecimalWire("0.75".parse().unwrap()),
                pd_schedule: Some(vec![(0.0, 0.0), (2.0, 0.2)]),
                lgd_override: None,
            },
            EclScenario {
                id: "down".into(),
                weight: DecimalWire("0.25".parse().unwrap()),
                pd_schedule: Some(vec![(0.0, 0.0), (2.0, 0.4)]),
                lgd_override: Some(0.5),
            },
        ];
        let config = CeclConfig::default();
        let result = compute_cecl(&exposure, &scenarios, &config).unwrap();

        let macro_scenarios = scenarios
            .iter()
            .map(|s| MacroScenario {
                id: s.id.clone(),
                weight: s.weight,
                lgd_override: s.lgd_override,
            })
            .collect::<Vec<_>>();
        let curves = scenarios
            .iter()
            .map(|s| {
                PdTermStructure::Curve(
                    RawPdCurve::new("BBB", s.pd_schedule.clone().unwrap()).unwrap(),
                )
            })
            .collect::<Vec<_>>();
        let mut rated = exposure.clone();
        rated.current_rating = Some("BBB".into());
        let direct = CeclEngine::new(
            config.clone(),
            macro_scenarios.iter().zip(&curves).collect(),
        )
        .unwrap()
        .compute_cecl(&rated)
        .unwrap();
        assert_eq!(result.ecl, direct.ecl);
        assert!((result.ecl - 11.0).abs() < 1e-12, "{}", result.ecl);

        let warm = CeclConfig {
            methodology: CeclMethodology::Warm,
            warm_annual_loss_rate: Some(0.01),
            ..CeclConfig::default()
        };
        let warm_result = compute_cecl(&exposure, &[], &warm).unwrap();
        assert!((warm_result.ecl - 2.0).abs() < 1e-12);

        let mut absent = scenarios.clone();
        absent[1].pd_schedule = None;
        assert!(compute_cecl(&exposure, &absent, &config).is_err());
        let mut short = scenarios;
        short[0].pd_schedule = Some(vec![(0.0, 0.0), (1.0, 0.1)]);
        assert!(compute_cecl(&exposure, &short, &config).is_err());
    }
}
