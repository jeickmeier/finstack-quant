//! Exact fiscal lags on a vintage-frozen time index.
//!
//! Fiscal period ordinals determine the neighbors of each row. Release and
//! fiscal-end cutoffs first freeze the visible panel, so a missing neighbor
//! inside an entity's observed span counts as a gap even in sorted input.
use crate::{Sample, SampleReason, SampleSpec, panel::sample::sample_through};
use finstack_quant_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Sampling frequency, forecast origin and as-of selection rules.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CalendarSpec {
    /// Positive observations per year on the supplied fiscal grid, e.g. four for quarterly.
    pub frequency: u32,
    /// Inclusive last period observable for this study. Leads stop at this ordinal.
    pub origin: i32,
    /// Input vintages, column units, membership and exact shifts in fiscal periods.
    pub sample: SampleSpec,
}

/// Per-column loss accounting for one shift on the selected calendar.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShiftLoss {
    /// Shifts falling outside the observed period range for the entity.
    pub endpoints: usize,
    /// Missing interior calendar rows, even if adjacent stored rows exist.
    pub gaps: usize,
    /// Null source or current cells, counted once for each affected result.
    pub missing: usize,
    /// Selected rows with a usable shifted value in this column.
    pub retained: usize,
}

/// Dated sample and counts for lagged, differenced and forward observations.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CalendarFit {
    /// Requested observation frequency per fiscal year, without resampling.
    pub frequency: u32,
    /// Inclusive origin ordinal supplied by the caller, even if no row closes there.
    pub origin: i32,
    /// Selected vintages with original input positions, present mask and shifted values.
    pub sample: Sample,
    /// Lag losses by column in source order.
    pub lag: Vec<ShiftLoss>,
    /// Lead losses by column in source order.
    pub lead: Vec<ShiftLoss>,
    /// Difference losses by column, with missing current values taking precedence.
    pub difference: Vec<ShiftLoss>,
}

/// Freeze a dated release panel at a forecast origin and audit exact shifts.
///
/// # Arguments
///
/// * `spec` - [`crate::CalendarSpec`] sets the last eligible fiscal ordinal
///   independently of the sample's fiscal-end and publication cutoffs. Supply a
///   positive number of observations per fiscal year and express shifts in grid
///   periods. The frequency labels the grid without resampling. Only observations
///   passing all three limits can supply shifted values.
///
/// # Returns
///
/// The selected sample plus one loss count per input column for each of
/// lag, lead and difference. Each selected row contributes to exactly one
/// category per shift and column, including when its current cell is null.
///
/// # Errors
/// Rejects a zero frequency or any invalid sample, including malformed future releases.
///
/// # References
///
/// Croushore and Stark (2001), [A real-time data set for macroeconomists](https://www.sciencedirect.com/science/article/pii/S0304407601000720),
/// motivate preserving the information available at each forecast origin.
/// The fiscal shift loss categories are specific to this function.
pub fn calendar_sample(spec: &CalendarSpec) -> Result<CalendarFit> {
    if spec.frequency == 0 {
        return Err(Error::Validation(
            "Sampling frequency must be positive".into(),
        ));
    }
    let selected = sample_through(&spec.sample, spec.origin)?;
    let k = selected.names.len();
    let mut lag = vec![ShiftLoss::default(); k];
    let mut lead = lag.clone();
    let mut difference = lag.clone();
    let mut spans = BTreeMap::new();
    for r in &selected.rows {
        let end = spans.entry(&r.entity).or_insert((r.period, r.period));
        end.1 = r.period;
    }
    for (i, r) in selected.rows.iter().enumerate() {
        let (start, end) = spans[&r.entity];
        let left = r
            .period
            .checked_sub_unsigned(selected.lag)
            .is_none_or(|p| p < start);
        let right = r
            .period
            .checked_add_unsigned(selected.lead)
            .is_none_or(|p| p > end);
        for (counts, reasons, endpoint) in [
            (&mut lag, &selected.lag_reasons[i], left),
            (&mut lead, &selected.lead_reasons[i], right),
            (&mut difference, &selected.difference_reasons[i], left),
        ] {
            for (count, reason) in counts.iter_mut().zip(reasons) {
                match reason {
                    None => count.retained += 1,
                    Some(SampleReason::MissingPeriod) if endpoint => count.endpoints += 1,
                    Some(SampleReason::MissingPeriod) => count.gaps += 1,
                    Some(_) => count.missing += 1,
                }
            }
        }
    }
    Ok(CalendarFit {
        frequency: spec.frequency,
        origin: spec.origin,
        sample: selected,
        lag,
        lead,
        difference,
    })
}
