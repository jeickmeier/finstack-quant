use std::collections::BTreeMap;

use finstack_quant_core::types::IssuerId;
use finstack_quant_core::{Error, Result};

use super::config::{BucketWeighting, PanelSpace};
use crate::credit::hierarchy::{IssuerBetaMode, IssuerBetaOverride, IssuerBetaPolicy};
use crate::credit::peel::{dts_spread_duration, dts_weight};
use crate::credit::units::decimal_to_bp;

/// Step 1: classify an issuer as `IssuerBeta` or `BucketOnly`.
///
/// Under `Dynamic { min_history, .. }` the gate counts the observations the
/// regression will actually use in the configured panel space: raw `Some`
/// levels for [`PanelSpace::Levels`], consecutive `Some` pairs (usable return
/// observations) for [`PanelSpace::Returns`]. Counting raw levels under
/// `Returns` would overstate the usable history on gappy panels.
pub(super) fn classify_mode(
    policy: &IssuerBetaPolicy,
    issuer: &IssuerId,
    spreads: &BTreeMap<IssuerId, Vec<Option<f64>>>,
    space: &PanelSpace,
) -> IssuerBetaMode {
    match policy {
        IssuerBetaPolicy::GloballyOff => IssuerBetaMode::BucketOnly,
        IssuerBetaPolicy::Dynamic {
            min_history,
            overrides,
        } => match overrides.get(issuer) {
            Some(IssuerBetaOverride::ForceIssuerBeta) => IssuerBetaMode::IssuerBeta,
            Some(IssuerBetaOverride::ForceBucketOnly) => IssuerBetaMode::BucketOnly,
            Some(IssuerBetaOverride::Auto) | None => {
                let count = spreads
                    .get(issuer)
                    .map(|s| match space {
                        PanelSpace::Levels => s.iter().filter(|v| v.is_some()).count(),
                        PanelSpace::Returns => s
                            .windows(2)
                            .filter(|w| w[0].is_some() && w[1].is_some())
                            .count(),
                    })
                    .unwrap_or(0);
                if count >= *min_history {
                    IssuerBetaMode::IssuerBeta
                } else {
                    IssuerBetaMode::BucketOnly
                }
            }
        },
    }
}

/// Working panel after step 2 (returns or levels).
pub(super) struct WorkingPanel {
    /// Generic factor series in the chosen space, length = dates.len() - 1 (Returns)
    /// or dates.len() (Levels).
    pub(super) generic: Vec<f64>,
    /// Aligned basis-point values after complete-panel validation.
    pub(super) issuers: BTreeMap<IssuerId, Vec<f64>>,
}

/// First-difference a sparse series: `d[t] = s[t+1] - s[t]` where both
/// observations exist, `None` otherwise. Length is `len - 1`.
pub(super) fn diff_sparse(series: &[Option<f64>]) -> Vec<Option<f64>> {
    series
        .windows(2)
        .map(|w| match (w[0], w[1]) {
            (Some(a), Some(b)) => Some(b - a),
            _ => None,
        })
        .collect()
}

/// Per-issuer, per-date bucket weights for the historical peel, aligned to
/// the working panel produced by [`build_working_panel`].
///
/// [`BucketWeighting::Equal`] yields `1.0` at every working-panel index.
/// [`BucketWeighting::Dts`] yields `SD_i (years) × S_i(t) (bp)` where `S_i(t)`
/// is the **contemporaneous** panel spread: under [`PanelSpace::Levels`] the
/// spread at date `t`, under [`PanelSpace::Returns`] the begin-of-period
/// spread of the move `t → t+1`. Using the as-of cross-section for every
/// historical date would leak end-of-window information into factor history
/// construction (names that widened into as-of would be overweighted
/// throughout the window), biasing betas and Σ for any backtest.
///
/// # Arguments
///
/// * `weighting` - Equal (`1.0` each) or DTS (`SD_years × spread_bp`).
/// * `space` - Working-panel space; controls the output length
///   (`dates.len()` for Levels, `dates.len() − 1` for Returns) and which
///   date's spread weights each observation.
/// * `spreads` - Complete history panel in decimal units; completeness is enforced by input validation.
/// * `spread_durations` - Duration in years, required and `> 0` when `Dts`.
///
/// # Errors
///
/// Returns [`Error::Validation`] when DTS is selected and a duration is
/// missing, non-finite, or `<= 0`, a panel observation is missing, or
/// `SD × spread_bp` is not `> 0` at any date.
pub(super) fn issuer_bucket_weight_series(
    weighting: BucketWeighting,
    space: &PanelSpace,
    spreads: &BTreeMap<IssuerId, Vec<Option<f64>>>,
    spread_durations: &BTreeMap<IssuerId, f64>,
) -> Result<BTreeMap<IssuerId, Vec<f64>>> {
    let mut out = BTreeMap::new();
    for (issuer, series) in spreads {
        let len = match space {
            PanelSpace::Levels => series.len(),
            PanelSpace::Returns => series.len().saturating_sub(1),
        };
        let weights = match weighting {
            BucketWeighting::Equal => vec![1.0; len],
            BucketWeighting::Dts => {
                let sd = dts_spread_duration(issuer, spread_durations)?;
                let mut weights = Vec::with_capacity(len);

                for t in 0..len {
                    let spread = series.get(t).copied().flatten().ok_or_else(|| {
                        Error::Validation(format!(
                            "dts weighting requires a spread (bp) for issuer {:?} at panel \
                             index {t}",
                            issuer.as_str()
                        ))
                    })?;
                    weights.push(dts_weight(
                        issuer,
                        sd,
                        decimal_to_bp(spread),
                        format_args!(" at panel index {t}"),
                    )?);
                }
                weights
            }
        };
        out.insert(issuer.clone(), weights);
    }
    Ok(out)
}

/// Difference a dense basis-point series once, preserving the original order.
pub(super) fn changes_in_place(levels: &mut Vec<f64>) -> Result<()> {
    for t in 1..levels.len() {
        let change = levels[t] - levels[t - 1];
        if !change.is_finite() {
            return Err(Error::Validation(format!(
                "nonfinite credit change at panel index {t}"
            )));
        }
        levels[t - 1] = change;
    }
    levels.pop();
    Ok(())
}

/// Convert decimal observations before differencing so adjacent basis-point
/// roundings and beginning-of-period weights agree with the retained source.
pub(super) fn build_working_panel(
    space: &PanelSpace,
    spreads: &BTreeMap<IssuerId, Vec<Option<f64>>>,
    generic: &[f64],
) -> Result<WorkingPanel> {
    let series = |mut levels: Vec<f64>| -> Result<Vec<f64>> {
        if matches!(space, PanelSpace::Returns) {
            changes_in_place(&mut levels)?;
        }
        Ok(levels)
    };
    let generic = series(generic.iter().copied().map(decimal_to_bp).collect())?;
    let mut issuers = BTreeMap::new();
    for (issuer, observations) in spreads {
        let levels = observations
            .iter()
            .map(|x| x.map(decimal_to_bp))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| Error::Validation(format!("missing credit history for {issuer}")))?;
        issuers.insert(issuer.clone(), series(levels)?);
    }
    Ok(WorkingPanel { generic, issuers })
}
