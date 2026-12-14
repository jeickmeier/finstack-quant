//! Schedule validation and ordered history shared by equity and commodity Asians.

use finstack_quant_core::dates::Date;
use finstack_quant_models::monte_carlo::payoff::asian::AveragingMethod;

/// Inputs for validating an Asian option schedule and fixing history.
pub(crate) struct AsianScheduleSpec<'a> {
    pub(crate) label: &'a str,
    pub(crate) instrument_id: &'a str,
    pub(crate) strike: f64,
    pub(crate) quantity: f64,
    pub(crate) expiry: Date,
    pub(crate) fixing_dates: &'a [Date],
    pub(crate) past_fixings: &'a [(Date, f64)],
    pub(crate) averaging_method: AveragingMethod,
    pub(crate) require_positive_all: bool,
}

/// Validate common Asian option schedule and fixing invariants shared by equity/FX
/// and commodity Asian contracts.
pub(crate) fn validate_asian_fixing_schedule(
    spec: &AsianScheduleSpec<'_>,
) -> finstack_quant_core::Result<()> {
    use finstack_quant_core::validation;

    validation::validate_f64_positive(spec.strike, &format!("{} strike", spec.label))?;
    validation::validate_f64_positive(spec.quantity, &format!("{} quantity", spec.label))?;
    if spec.fixing_dates.is_empty() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{} requires at least one fixing date",
            spec.label
        )));
    }
    if spec
        .fixing_dates
        .windows(2)
        .any(|dates| dates[0] >= dates[1])
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{} fixing_dates must be strictly increasing",
            spec.label
        )));
    }
    if spec.fixing_dates.iter().any(|date| *date > spec.expiry) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{} fixing_dates cannot extend beyond expiry",
            spec.label
        )));
    }
    let mut observed = std::collections::BTreeSet::new();
    for (date, value) in spec.past_fixings {
        if spec.fixing_dates.binary_search(date).is_err() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{} '{}' has a past fixing for {date}, which is not a scheduled fixing date",
                spec.label, spec.instrument_id
            )));
        }
        if !observed.insert(*date) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{} '{}' has duplicate past fixing for {date}",
                spec.label, spec.instrument_id
            )));
        }
        validation::validate_f64_finite(*value, &format!("{} realized-fixing value", spec.label))?;
        if (spec.require_positive_all
            || matches!(spec.averaging_method, AveragingMethod::Geometric))
            && *value <= 0.0
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{} '{}' fixing on {date} must be positive and finite, got {value}",
                spec.label, spec.instrument_id
            )));
        }
    }
    Ok(())
}

/// Realized levels in contractual order, after schedule and coverage checks.
pub(crate) fn observed_fixings(past_fixings: &[(Date, f64)], as_of: Date) -> Vec<f64> {
    let mut rows: Vec<_> = past_fixings
        .iter()
        .copied()
        .filter(|(date, _)| *date <= as_of)
        .collect();
    rows.sort_unstable_by_key(|(date, _)| *date);
    rows.into_iter().map(|(_, value)| value).collect()
}
