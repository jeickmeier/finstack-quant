//! IFRS 9 stage classification engine.
//!
//! Implements the waterfall logic for assigning exposures to impairment stages
//! based on quantitative triggers (PD delta, DPD backstops) and qualitative
//! flags (watchlist, forbearance, adverse conditions).
//!
//! The classification waterfall is:
//! 1. Stage 3 DPD backstop: DPD >= `dpd_stage3_threshold` (absolute, non-rebuttable)
//! 2. Stage 3 qualitative default evidence (IFRS 9 B5.5.37 "unlikely to
//!    pay"): bankruptcy / distressed modification / cross-default / user-
//!    supplied default-evidence flags.
//! 3. Stage 2 quantitative: PD delta exceeds thresholds (absolute OR relative),
//!    OR rating downgrade exceeds the configured notch threshold (IFRS 9
//!    B5.5.17(f))
//! 4. Stage 2 qualitative SICR flags (IFRS 9 B5.5.17)
//! 5. Stage 2 DPD backstop: DPD >= `dpd_stage2_threshold` (rebuttable presumption)
//! 6. Curing: If previously Stage 2/3 and now meets cure criteria, allow step-down
//! 7. Default: Stage 1
//!
//! # Comparator convention
//!
//! Stage 2/3 DPD backstops fire when `days_past_due >= threshold`. Defaults
//! are 30 / 90, so 30 DPD is Stage 2 and 90 DPD is Stage 3. This matches
//! CECL's impaired-DPD test and common bank / Basel IRB practice. IFRS 9
//! B5.5.37's "more than 30 / 90 days" wording is not applied literally.
//!
//! # References
//!
//! - IFRS 9 Financial Instruments, Section 5.5 -- Impairment `docs/REFERENCES.md#ifrs-9-impairment`
//! - IFRS 9 B5.5.17 -- Qualitative indicators of SICR `docs/REFERENCES.md#ifrs-9-impairment`
//! - IFRS 9 B5.5.19 -- 30 days past due rebuttable presumption `docs/REFERENCES.md#ifrs-9-impairment`
//! - IFRS 9 B5.5.37 -- 90 days past due default presumption `docs/REFERENCES.md#ifrs-9-impairment`

use finstack_quant_core::Result;
use finstack_quant_models::credit::migration::RatingScale;
use serde::{Deserialize, Serialize};

use super::types::{Exposure, Stage};

/// Reason for stage assignment (audit trail).
///
/// Each variant captures the specific values that triggered the classification,
/// enabling regulatory reporting and model governance review.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum StagingTrigger {
    /// DPD exceeded Stage 3 threshold.
    DpdStage3 {
        /// Actual days past due.
        dpd: u32,
        /// Configured threshold.
        threshold: u32,
    },
    /// Objective evidence of default (IFRS 9 B5.5.37 "unlikely to pay").
    Stage3Qualitative {
        /// Name of the default-evidence flag (e.g. `bankruptcy`,
        /// `distressed_modification`, `cross_default`, or a user
        /// supplied key from `other_default_evidence`).
        flag: String,
    },
    /// Absolute PD increase exceeded threshold.
    PdDeltaAbsolute {
        /// Actual PD delta (current minus origination).
        delta: f64,
        /// Configured threshold.
        threshold: f64,
    },
    /// Relative PD increase exceeded threshold.
    PdDeltaRelative {
        /// Actual ratio (current PD / origination PD).
        ratio: f64,
        /// Configured threshold.
        threshold: f64,
    },
    /// Rating downgraded by N or more notches (IFRS 9 B5.5.17(f): external
    /// credit rating downgrade as a SICR indicator).
    ///
    /// Notches are counted as `position(current) - position(origination)`
    /// on the configured rating scale (see
    /// [`StagingConfig::rating_scale_labels`]); a value of `notches >=
    /// threshold` fires this trigger.
    RatingDowngrade {
        /// Actual downgrade notches.
        notches: u32,
        /// Configured threshold.
        threshold: u32,
    },
    /// DPD exceeded Stage 2 backstop.
    DpdStage2 {
        /// Actual days past due.
        dpd: u32,
        /// Configured threshold.
        threshold: u32,
    },
    /// Qualitative flag active.
    Qualitative {
        /// Name of the active flag.
        flag: String,
    },
    /// No triggers active: Stage 1 default.
    NoTrigger,
}

impl core::fmt::Display for StagingTrigger {
    /// Render the trigger as a short human-readable reason string.
    ///
    /// This is the canonical trigger-reason wire text consumed by the host
    /// bindings (e.g. Python `classify_stage`); treat the exact format as a
    /// stable contract.
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            StagingTrigger::DpdStage3 { dpd, threshold } => {
                write!(f, "dpd_stage3 (dpd={} >= {})", dpd, threshold)
            }
            StagingTrigger::DpdStage2 { dpd, threshold } => {
                write!(f, "dpd_stage2 (dpd={} >= {})", dpd, threshold)
            }
            StagingTrigger::PdDeltaAbsolute { delta, threshold } => {
                write!(
                    f,
                    "pd_delta_absolute (delta={:.4} > {:.4})",
                    delta, threshold
                )
            }
            StagingTrigger::PdDeltaRelative { ratio, threshold } => {
                write!(
                    f,
                    "pd_delta_relative (ratio={:.2}x > {:.2}x)",
                    ratio, threshold
                )
            }
            StagingTrigger::RatingDowngrade { notches, threshold } => {
                write!(f, "rating_downgrade ({} >= {} notches)", notches, threshold)
            }
            StagingTrigger::Qualitative { flag } => write!(f, "qualitative:{}", flag),
            StagingTrigger::Stage3Qualitative { flag } => {
                write!(f, "stage3_qualitative:{}", flag)
            }
            StagingTrigger::NoTrigger => write!(f, "no_trigger"),
        }
    }
}

/// Result of stage classification with audit trail.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct StageResult {
    /// Assigned stage.
    pub stage: Stage,
    /// Which trigger(s) caused the classification.
    pub triggers: Vec<StagingTrigger>,
    /// Whether the exposure was cured from a higher stage.
    pub cured: bool,
}

/// Configuration for IFRS 9 stage classification.
///
/// Controls the quantitative and qualitative thresholds used in the staging
/// waterfall, plus curing rules for step-down from higher stages.
///
/// Every field may be omitted from the serde document: an omitted field takes
/// its value from [`StagingConfig::default`] (the embedded default IFRS 9
/// policy). An explicit `null` `pd_delta_relative` disables the relative
/// trigger. Unknown keys are rejected.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct StagingConfig {
    /// Absolute PD increase threshold for SICR (e.g., 0.01 = 1 pp).
    /// If the lifetime PD has increased by more than this amount since
    /// origination, the exposure is classified as Stage 2.
    pub pd_delta_absolute: f64,

    /// Relative PD increase threshold for SICR (e.g., 2.0 = PD doubled).
    /// `Some(threshold)` applies current_pd / origination_pd > threshold;
    /// the threshold must be finite and non-negative. `None` disables this
    /// trigger. Positive current PD against zero origination PD is undefined
    /// and errors when this trigger is enabled; both PDs zero mean no increase.
    /// Default: `Some(2.0)`.
    pub pd_delta_relative: Option<f64>,

    /// Rating downgrade notches that trigger Stage 2 (IFRS 9 B5.5.17(f):
    /// external credit rating downgrade as a SICR indicator).
    ///
    /// Staging fires [`StagingTrigger::RatingDowngrade`] when
    /// `position(current) - position(origination) >= rating_downgrade_notches`
    /// on the configured scale (see [`Self::rating_scale_labels`]). Example:
    /// 3 means a 3-notch downgrade from origination triggers SICR. A `0`
    /// threshold disables the trigger entirely.
    pub rating_downgrade_notches: u32,

    /// Ordered rating-scale labels (best -> worst) used to count downgrade
    /// notches for the `rating_downgrade_notches` trigger. When `None`, the
    /// core 10-state S&P/Fitch scale (AAA, AA, A, BBB, BB, B, CCC, CC, C, D)
    /// is used. Ratings not present on the scale never fire the trigger.
    pub rating_scale_labels: Option<Vec<String>>,

    /// DPD threshold for Stage 2 backstop (IFRS 9 B5.5.19 rebuttable
    /// presumption). Default: 30.
    pub dpd_stage2_threshold: u32,

    /// DPD threshold for Stage 3 (absolute backstop). Default: 90.
    pub dpd_stage3_threshold: u32,

    /// Whether any qualitative SICR flag triggers Stage 2.
    pub qualitative_triggers_enabled: bool,

    /// Whether objective default-evidence flags (bankruptcy,
    /// distressed modification, cross-default,
    /// `other_default_evidence`) trigger Stage 3 classification,
    /// independently of the 90 DPD backstop. Defaults to `true`.
    ///
    /// Disable only when such triggers are controlled by an upstream
    /// credit-event engine that already mapped them into DPD or
    /// previous-stage state.
    pub stage3_qualitative_triggers_enabled: bool,

    /// Curing configuration: minimum consecutive performing periods
    /// required to move from Stage 2 back to Stage 1. Default: 3.
    ///
    /// The default is a pragmatic 3-period observation window; EBA
    /// GL on default uses a 3-month probation for Stage 2 → 1 (see
    /// EBA/GL/2016/07 §32).
    pub cure_periods_stage2_to_1: u32,

    /// Curing configuration: minimum consecutive performing periods
    /// required to move from Stage 3 to Stage 2. Default: 12.
    ///
    /// The default matches the EBA GL on default probation window of
    /// 12 months for cure out of default (EBA/GL/2016/07 §71–§72). If
    /// your internal policy uses a shorter probation, override this
    /// field explicitly.
    pub cure_periods_stage3_to_2: u32,
}

impl StagingConfig {
    /// Validate the enabled quantitative SICR thresholds.
    ///
    /// The absolute threshold is a non-negative decimal PD increase. An
    /// enabled relative threshold is a non-negative multiplier; `None`
    /// disables that test. Both enabled thresholds must be finite.
    ///
    /// # Errors
    ///
    /// Returns a validation error for a negative or non-finite threshold.
    pub fn validate(&self) -> Result<()> {
        if !self.pd_delta_absolute.is_finite()
            || self.pd_delta_absolute < 0.0
            || self
                .pd_delta_relative
                .is_some_and(|threshold| !threshold.is_finite() || threshold < 0.0)
        {
            return Err(finstack_quant_core::Error::Validation(
                "Enabled staging thresholds must be non-negative and finite".into(),
            ));
        }
        Ok(())
    }
}

/// Count downgrade notches between two rating labels on the configured scale.
///
/// Returns `None` when either label is absent from the scale (the trigger is
/// skipped rather than erroring, so custom label sets remain usable without a
/// configured scale) or when the move is not a downgrade. The default scale
/// is core's 10-state S&P/Fitch [`RatingScale::standard`] label list.
fn rating_downgrade_notches(orig: &str, curr: &str, config: &StagingConfig) -> Option<u32> {
    let default_labels;
    let labels: &[String] = match &config.rating_scale_labels {
        Some(labels) => labels.as_slice(),
        None => {
            default_labels = RatingScale::standard().labels().to_vec();
            &default_labels
        }
    };
    let orig_idx = labels.iter().position(|l| l == orig)?;
    let curr_idx = labels.iter().position(|l| l == curr)?;
    (curr_idx > orig_idx).then(|| (curr_idx - orig_idx) as u32)
}

pub(super) fn classify_stage_with_pds(
    exposure: &Exposure,
    config: &StagingConfig,
    pds: impl FnOnce() -> Result<Option<(f64, f64)>>,
) -> Result<StageResult> {
    config.validate()?;
    if !exposure.remaining_maturity_years.is_finite() || exposure.remaining_maturity_years < 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "Staging maturity must be non-negative and finite".into(),
        ));
    }
    let mut triggers = Vec::new();

    // 1. Stage 3 DPD backstop (non-rebuttable)
    if exposure.days_past_due >= config.dpd_stage3_threshold {
        triggers.push(StagingTrigger::DpdStage3 {
            dpd: exposure.days_past_due,
            threshold: config.dpd_stage3_threshold,
        });
        return Ok(StageResult {
            stage: Stage::Stage3,
            triggers,
            cured: false,
        });
    }

    // 2. Stage 3 qualitative: objective evidence of default
    //    (IFRS 9 B5.5.37 "unlikely to pay"). Collect every active flag
    //    so the audit trail captures all of them, not just the first.
    if config.stage3_qualitative_triggers_enabled
        && exposure.qualitative_flags.has_default_evidence()
    {
        for flag in exposure.qualitative_flags.active_default_evidence() {
            triggers.push(StagingTrigger::Stage3Qualitative { flag });
        }
        return Ok(StageResult {
            stage: Stage::Stage3,
            triggers,
            cured: false,
        });
    }

    // PD snapshots are independent of the labels used for rating-notch tests.
    if let Some((orig_pd, curr_pd)) = pds()? {
        if !(0.0..=1.0).contains(&orig_pd) || !(0.0..=1.0).contains(&curr_pd) {
            return Err(finstack_quant_core::Error::Validation(
                "Staging PDs must be finite probabilities in [0, 1]".into(),
            ));
        }
        let delta = curr_pd - orig_pd;
        if delta > config.pd_delta_absolute {
            triggers.push(StagingTrigger::PdDeltaAbsolute {
                delta,
                threshold: config.pd_delta_absolute,
            });
        }

        if let Some(threshold) = config.pd_delta_relative {
            // Both zero means no increase. Otherwise the ratio must be
            // representable, including when its original-PD denominator is zero.
            if orig_pd > 0.0 || curr_pd > 0.0 {
                let ratio = curr_pd / orig_pd;
                if !ratio.is_finite() {
                    return Err(finstack_quant_core::Error::Validation(
                        "Relative PD ratio is not representable as a finite value".into(),
                    ));
                }
                if ratio > threshold {
                    triggers.push(StagingTrigger::PdDeltaRelative { ratio, threshold });
                }
            }
        }
    }

    if let (Some(orig_rating), Some(curr_rating)) =
        (&exposure.origination_rating, &exposure.current_rating)
    {
        // 3b. Stage 2 quantitative: rating downgrade in notches
        //     (IFRS 9 B5.5.17(f)). A zero threshold disables the trigger.
        if config.rating_downgrade_notches > 0
            && let Some(notches) = rating_downgrade_notches(orig_rating, curr_rating, config)
            && notches >= config.rating_downgrade_notches
        {
            triggers.push(StagingTrigger::RatingDowngrade {
                notches,
                threshold: config.rating_downgrade_notches,
            });
        }
    }

    // 4. Stage 2 qualitative SICR flags
    if config.qualitative_triggers_enabled && exposure.qualitative_flags.any_active() {
        for flag_name in exposure.qualitative_flags.active_flags() {
            triggers.push(StagingTrigger::Qualitative { flag: flag_name });
        }
    }

    // 5. Stage 2 DPD backstop
    if exposure.days_past_due >= config.dpd_stage2_threshold {
        triggers.push(StagingTrigger::DpdStage2 {
            dpd: exposure.days_past_due,
            threshold: config.dpd_stage2_threshold,
        });
    }

    // If any Stage 2 trigger fired, classify as Stage 2 — but respect the
    // Stage 3 -> Stage 2 cure probation. An exposure that was credit-
    // impaired last period must stay in Stage 3 until it has accumulated
    // `cure_periods_stage3_to_2` consecutive performing periods; otherwise
    // the fact that today it "only" exhibits Stage-2 behaviour would let
    // it bypass probation, which IFRS 9 B5.5.26 / EBA GL on default do
    // not permit.
    if !triggers.is_empty() {
        if let Some(Stage::Stage3) = &exposure.previous_stage
            && exposure.consecutive_performing_periods < config.cure_periods_stage3_to_2
        {
            return Ok(StageResult {
                stage: Stage::Stage3,
                triggers,
                cured: false,
            });
        }
        return Ok(StageResult {
            stage: Stage::Stage2,
            triggers,
            cured: false,
        });
    }

    // 6. Curing logic: no Stage 2/3 triggers fired in this period, so
    //    if the obligor was previously in a higher stage, we walk the
    //    probation ladder. Probation windows are taken from
    //    `config.cure_periods_stage*`:
    //
    //    - Stage 2 → Stage 1 requires `cure_periods_stage2_to_1`.
    //    - Stage 3 → Stage 2 requires `cure_periods_stage3_to_2`.
    //    - Stage 3 → Stage 1 requires
    //      `cure_periods_stage3_to_2 + cure_periods_stage2_to_1`
    //      (full-cure after passing through Stage 2 probation).
    let periods = exposure.consecutive_performing_periods;
    let (stage, cured) = match exposure.previous_stage {
        Some(Stage::Stage3) => {
            if periods < config.cure_periods_stage3_to_2 {
                (Stage::Stage3, false)
            } else if periods
                < config
                    .cure_periods_stage3_to_2
                    .saturating_add(config.cure_periods_stage2_to_1)
            {
                (Stage::Stage2, true)
            } else {
                (Stage::Stage1, true)
            }
        }
        Some(Stage::Stage2) => {
            if periods < config.cure_periods_stage2_to_1 {
                (Stage::Stage2, false)
            } else {
                (Stage::Stage1, true)
            }
        }
        Some(Stage::Stage1) | None => (Stage::Stage1, false),
    };

    Ok(StageResult {
        stage,
        triggers: vec![StagingTrigger::NoTrigger],
        cured,
    })
}

/// Rating-keyed cumulative PD curves; each key is its curve's rating label.
#[cfg(test)]
pub(super) type Curves = indexmap::IndexMap<String, super::types::RawPdCurve>;

/// Cap on the SICR lifetime-PD comparison horizon, in years.
#[cfg(test)]
const MAX_SICR_HORIZON_YEARS: f64 = 30.0;

/// Stage an exposure from rating-keyed reporting and origination curves,
/// feeding the conditional origination PD over the remaining window and
/// the current cumulative PD to the live staging waterfall.
#[cfg(test)]
pub(super) fn classify_from_curves(
    exposure: &Exposure,
    current: &Curves,
    origination: &Curves,
    elapsed_years: f64,
    config: &StagingConfig,
) -> Result<StageResult> {
    if !elapsed_years.is_finite() || elapsed_years < 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "elapsed_years must be finite and non-negative".into(),
        ));
    }
    let pd = |curves: &Curves, rating: &str, t: f64| {
        curves
            .get(rating)
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "rating '{rating}' is absent from its PD source"
                ))
            })?
            .cumulative_pd(rating, t)
    };
    classify_stage_with_pds(exposure, config, || {
        for (rating, source, snapshot) in [
            (
                exposure.origination_rating.as_ref(),
                origination,
                "origination",
            ),
            (exposure.current_rating.as_ref(), current, "current"),
        ] {
            if let Some(rating) = rating
                && !source.contains_key(rating)
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{snapshot} rating '{rating}' is absent from its PD source"
                )));
            }
        }
        let (Some(orig), Some(curr)) = (&exposure.origination_rating, &exposure.current_rating)
        else {
            return Ok(None);
        };
        let horizon = exposure
            .remaining_maturity_years
            .min(MAX_SICR_HORIZON_YEARS);
        let end_years = elapsed_years + horizon;
        if !end_years.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "elapsed_years plus SICR horizon must be finite".into(),
            ));
        }
        let orig_start = pd(origination, orig, elapsed_years)?;
        let orig_end = pd(origination, orig, end_years)?;
        if !(0.0..1.0).contains(&orig_start) || !(orig_start..=1.0).contains(&orig_end) {
            return Err(finstack_quant_core::Error::Validation(
                "Origination PDs must be finite and non-decreasing in [0, 1], with positive survival at elapsed_years".into(),
            ));
        }
        Ok(Some((
            (orig_end - orig_start) / (1.0 - orig_start),
            pd(current, curr, horizon)?,
        )))
    })
}

#[cfg(test)]
pub(super) fn curves<const N: usize>(entries: [(&str, Vec<(f64, f64)>); N]) -> Curves {
    entries
        .into_iter()
        .map(|(rating, knots)| {
            (
                rating.to_string(),
                super::types::RawPdCurve::new(rating, knots).expect("valid PD curve"),
            )
        })
        .collect()
}

#[cfg(test)]
#[path = "tests/staging.rs"]
mod tests;
