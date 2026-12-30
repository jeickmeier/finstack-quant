//! Exact fiscal lags on a vintage-frozen time index.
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
    /// Usable observations.
    pub retained: usize,
}

/// Dated sample and counts for lagged, differenced and forward observations.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CalendarFit {
    /// Observations per fiscal year.
    pub frequency: u32,
    /// Last eligible fiscal period.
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
/// * `spec` - Positive sampling frequency, inclusive origin ordinal and the
///   sample's independent fiscal-end and release day cutoffs. Only releases
///   satisfying all three limits can supply a cell or a shift.
///
/// # Errors
/// Rejects a zero frequency or any invalid sample, including malformed future releases.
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
