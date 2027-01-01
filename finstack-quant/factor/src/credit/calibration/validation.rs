use finstack_quant_core::types::IssuerId;
use finstack_quant_core::validation::{
    validate_f64_non_negative, validate_f64_open_unit_interval, validate_f64_positive,
    validate_f64_unit_interval,
};
use finstack_quant_core::{Error, Result};

use super::config::{
    BetaShrinkage, BucketWeighting, CovarianceStrategy, CreditCalibrationConfig, VolModelChoice,
};
use super::inputs::CreditCalibrationInputs;
use crate::credit::peel::dts_spread_duration;
use crate::credit::units::validate_decimal_spread;

pub(super) fn validation_err(msg: impl Into<String>) -> Error {
    Error::Validation(msg.into())
}

pub(super) fn validate_calibration_config(config: &CreditCalibrationConfig) -> Result<()> {
    if config.min_residual_peers.is_some_and(|n| n < 2) {
        return Err(validation_err(
            "CreditCalibrator: min_residual_peers must be at least 2",
        ));
    }
    if config.allow_global_residual_proxy && config.min_residual_peers.is_none() {
        return Err(validation_err(
            "CreditCalibrator: allow_global_residual_proxy requires min_residual_peers",
        ));
    }
    if let BetaShrinkage::TowardOne { alpha } = config.beta_shrinkage {
        validate_f64_unit_interval(alpha, "CreditCalibrator: beta_shrinkage alpha")?;
    }

    if let CovarianceStrategy::Ridge { alpha } = config.covariance_strategy {
        validate_f64_non_negative(alpha, "CreditCalibrator: ridge alpha")?;
    }

    if let VolModelChoice::Ewma { lambda } = config.vol_model {
        validate_f64_open_unit_interval(lambda, "CreditCalibrator: ewma lambda")?;
    }

    if config.correlation_repair.max_iter == 0 {
        return Err(validation_err(
            "CreditCalibrator: correlation_repair.max_iter must be >= 1",
        ));
    }
    validate_f64_open_unit_interval(
        config.correlation_repair.tol,
        "CreditCalibrator: correlation_repair.tol",
    )?;
    validate_f64_non_negative(
        config.correlation_repair.max_distance,
        "CreditCalibrator: correlation_repair.max_distance",
    )?;

    config.hierarchy.validate_dimensions()?;
    let thresholds = &config.min_bucket_size_per_level.per_level;
    if thresholds.len() != config.hierarchy.levels.len() || thresholds.contains(&0) {
        return Err(validation_err(
            "CreditCalibrator: min_bucket_size_per_level requires one positive threshold per hierarchy level",
        ));
    }
    if matches!(config.panel_frequency, super::config::PanelFrequency::Daily)
        != config.daily_calendar.is_some()
    {
        return Err(validation_err(
            "CreditCalibrator: daily_calendar must be provided exactly for Daily panels",
        ));
    }
    Ok(())
}

pub(super) fn validate_calibration_inputs(
    inputs: &CreditCalibrationInputs,
    config: &CreditCalibrationConfig,
) -> Result<()> {
    let dates = &inputs.history_panel.dates;
    if dates.is_empty() {
        return Err(validation_err(
            "CreditCalibrator: history_panel.dates is empty",
        ));
    }
    if dates.len() < 3 {
        return Err(validation_err(format!(
            "CreditCalibrator: history_panel requires at least 3 dates to form 2 aligned bp-change observations, got {}",
            dates.len()
        )));
    }
    if inputs.generic_factor.values.len() != dates.len() {
        return Err(validation_err(format!(
            "CreditCalibrator: generic_factor.values length {} != dates length {}",
            inputs.generic_factor.values.len(),
            dates.len()
        )));
    }
    for (issuer, series) in &inputs.history_panel.spreads {
        if series.len() != dates.len() {
            return Err(validation_err(format!(
                "CreditCalibrator: spread series for issuer {:?} has length {}, expected {}",
                issuer.as_str(),
                series.len(),
                dates.len()
            )));
        }
    }

    // Date grid must be strictly increasing (sorted, no duplicates): every
    // downstream step (differencing, as_of lookup, history alignment) assumes
    // it, and a shuffled or duplicated grid would silently corrupt returns.
    for pair in dates.windows(2) {
        if pair[0] >= pair[1] {
            return Err(validation_err(format!(
                "CreditCalibrator: history_panel.dates must be strictly increasing; \
                 found {:?} followed by {:?}",
                pair[0], pair[1]
            )));
        }
    }

    if inputs.history_panel.observation_cut.trim().is_empty()
        || inputs.history_panel.observation_cut != inputs.generic_factor.observation_cut
    {
        return Err(validation_err(
            "CreditCalibrator: issuer and generic series require the same nonblank observation_cut",
        ));
    }
    validate_regular_grid(dates, config)?;

    // The anchor must be the panel end. An earlier as_of would let
    // post-as_of history leak into betas, vols, and correlations
    // (look-ahead), silently invalidating any backtest built on the
    // artifact. Callers wanting an earlier anchor must truncate the panel.
    if let Some(last) = inputs.history_panel.dates.last()
        && inputs.as_of != *last
    {
        return Err(validation_err(format!(
            "CreditCalibrator: as_of {:?} must equal the last panel date {:?}; \
                 calibrating with history after as_of is look-ahead — truncate \
                 history_panel (and generic_factor.values) at as_of instead",
            inputs.as_of, last
        )));
    }

    // The anchor cross-section must cover exactly the calibrated universe.
    // A history issuer missing from `as_of_spreads` would silently receive
    // `adder_at_anchor = 0.0` and shift every bucket peer's anchor mean; an
    // asof-only issuer would silently enter anchor bucket means with unit
    // betas while receiving no artifact row. Both directions are data gaps
    // the caller must resolve explicitly.
    let history_only: Vec<&str> = inputs
        .history_panel
        .spreads
        .keys()
        .filter(|id| !inputs.as_of_spreads.contains_key(*id))
        .map(IssuerId::as_str)
        .collect();
    if !history_only.is_empty() {
        return Err(validation_err(format!(
            "CreditCalibrator: as_of_spreads is missing {} issuer(s) present in \
             history_panel.spreads (first few: {:?}); supply an as_of spread for \
             every calibrated issuer",
            history_only.len(),
            &history_only[..history_only.len().min(5)]
        )));
    }
    let asof_only: Vec<&str> = inputs
        .as_of_spreads
        .keys()
        .filter(|id| !inputs.history_panel.spreads.contains_key(*id))
        .map(IssuerId::as_str)
        .collect();
    if !asof_only.is_empty() {
        return Err(validation_err(format!(
            "CreditCalibrator: as_of_spreads contains {} issuer(s) absent from \
             history_panel.spreads (first few: {:?}); anchor-only issuers would \
             distort bucket anchors without receiving an artifact row",
            asof_only.len(),
            &asof_only[..asof_only.len().min(5)]
        )));
    }

    for (idx, value) in inputs.generic_factor.values.iter().copied().enumerate() {
        validate_decimal_spread(
            format_args!("CreditCalibrator: generic_factor.values[{idx}]"),
            value,
        )?;
    }

    for (issuer, series) in &inputs.history_panel.spreads {
        for (idx, value) in series.iter().copied().enumerate() {
            let Some(spread) = value else {
                return Err(validation_err(format!(
                    "CreditCalibrator: spread series for issuer {:?} is missing an \
                     observation at index {idx} (date {:?}); the panel must be \
                     fully aligned with no None entries",
                    issuer.as_str(),
                    inputs.history_panel.dates.get(idx)
                )));
            };
            validate_decimal_spread(
                format_args!(
                    "CreditCalibrator: spread series for issuer {:?} at index {idx}",
                    issuer.as_str()
                ),
                spread,
            )?;
        }
    }

    for (issuer, spread) in &inputs.as_of_spreads {
        validate_decimal_spread(
            format_args!(
                "CreditCalibrator: as_of_spreads for issuer {:?}",
                issuer.as_str()
            ),
            *spread,
        )?;
        let last = inputs
            .history_panel
            .spreads
            .get(issuer)
            .and_then(|series| series.last())
            .copied()
            .flatten();
        if last != Some(*spread) {
            return Err(validation_err(format!(
                "CreditCalibrator: as_of_spreads for issuer {issuer} must equal the final panel observation"
            )));
        }
    }

    if let crate::credit::hierarchy::IssuerBetaPolicy::Dynamic { overrides, .. } = &config.policy
        && let Some(issuer) = overrides
            .keys()
            .find(|id| !inputs.history_panel.spreads.contains_key(*id))
    {
        return Err(validation_err(format!(
            "CreditCalibrator: beta override for issuer {issuer} outside the calibrated universe"
        )));
    }

    for (issuer, vol) in &inputs.idiosyncratic_overrides {
        if !inputs.history_panel.spreads.contains_key(issuer) {
            return Err(validation_err(format!(
                "CreditCalibrator: override for issuer {:?} outside the calibrated universe",
                issuer.as_str()
            )));
        }
        if !crate::credit::units::decimal_to_bp(*vol).is_finite() {
            return Err(validation_err(format!(
                "CreditCalibrator: override for issuer {:?} outside representable bp range",
                issuer.as_str()
            )));
        }
        validate_f64_non_negative(
            *vol,
            &format!(
                "CreditCalibrator: idiosyncratic override for issuer {:?}",
                issuer.as_str()
            ),
        )?;
    }

    match config.bucket_weighting {
        // Equal weights do not consume durations, but supplied values
        // persist in both the issuer rows and the replay inputs.
        BucketWeighting::Equal => {
            for (issuer, duration) in &inputs.spread_durations {
                validate_f64_positive(
                    *duration,
                    &format!("CreditCalibrator: spread_duration for issuer {issuer}"),
                )?;
            }
        }
        BucketWeighting::Dts => {
            for issuer in inputs.history_panel.spreads.keys() {
                dts_spread_duration(issuer, &inputs.spread_durations).map_err(|err| match err {
                    Error::Validation(message) => {
                        validation_err(format!("CreditCalibrator: {message}"))
                    }
                    other => other,
                })?;
            }
            let extra: Vec<&str> = inputs
                .spread_durations
                .keys()
                .filter(|id| !inputs.history_panel.spreads.contains_key(*id))
                .map(IssuerId::as_str)
                .collect();
            if !extra.is_empty() {
                return Err(validation_err(format!(
                    "CreditCalibrator: spread_durations contains {} issuer(s) absent \
                     from history_panel.spreads (first few: {:?})",
                    extra.len(),
                    &extra[..extra.len().min(5)]
                )));
            }
        }
    }

    Ok(())
}

fn validate_regular_grid(
    dates: &[finstack_quant_core::dates::Date],
    config: &CreditCalibrationConfig,
) -> Result<()> {
    use finstack_quant_core::dates::DateExt;

    if dates.is_empty() {
        return Ok(());
    }
    let frequency = config.panel_frequency;
    if frequency == super::config::PanelFrequency::Daily {
        let id = config
            .daily_calendar
            .as_deref()
            .ok_or_else(|| validation_err("CreditCalibrator: missing daily_calendar"))?;
        let calendar = finstack_quant_core::dates::calendar_by_id_strict(id)?;
        for (idx, &date) in dates.iter().enumerate() {
            if !calendar.is_business_day(date)? {
                return Err(validation_err(format!(
                    "CreditCalibrator: Daily observation on closed weekend or holiday {date} in {id}"
                )));
            }
            if idx > 0 {
                let expected = dates[idx - 1].add_business_days(1, calendar)?;
                if date != expected {
                    return Err(validation_err(format!(
                        "CreditCalibrator: Daily grid gap in {id}, expected {expected}, got {date}"
                    )));
                }
            }
        }
        return Ok(());
    }
    let origin = dates[0];
    for (idx, actual) in dates.iter().copied().enumerate() {
        let steps = i32::try_from(idx).map_err(|_| {
            validation_err("CreditCalibrator: history_panel.dates is longer than i32::MAX")
        })?;
        let expected = frequency.month_grid_date_after(origin, steps)?;
        if actual != expected {
            return Err(validation_err(format!(
                "CreditCalibrator: history_panel.dates is not a regular {frequency:?} \
                 grid; at index {idx} expected {expected:?}, got {actual:?}"
            )));
        }
    }
    Ok(())
}
