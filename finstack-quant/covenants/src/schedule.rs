//! Covenant threshold schedules (piecewise-constant step-downs).
//!
//! [`ThresholdSchedule`] stores a piecewise-constant mapping from dates to
//! typed [`CovenantValue`] thresholds, sorted ascending. The effective threshold
//! for a test date is the last entry with date `<=` test date.

use crate::engine::value::CovenantValue;
use crate::wire::{parse_strict_json, to_canonical_json_string};
use finstack_quant_core::dates::Date;
use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize};

/// Piecewise-constant threshold schedule for covenants.
///
/// Entries are stored sorted by date ascending and must all share the same
/// [`CovenantValue`] domain and currency. If no entry applies on a test date,
/// [`ThresholdSchedule::threshold_for`] returns `None`.
#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
pub struct ThresholdSchedule(
    #[schemars(with = "Vec<(finstack_quant_core::wire::DateWire, CovenantValue)>")]
    Vec<(Date, CovenantValue)>,
);

impl<'de> Deserialize<'de> for ThresholdSchedule {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let entries = Vec::<(Date, CovenantValue)>::deserialize(deserializer)?;
        Self::new(entries).map_err(serde::de::Error::custom)
    }
}

impl ThresholdSchedule {
    /// Create a validated threshold schedule, sorting entries by date.
    ///
    /// # Arguments
    ///
    /// * `entries` - Effective dates and finite threshold values sharing a
    ///   single domain/currency. Dates may be supplied in any order but must be unique.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] when a threshold is non-finite, entries mix
    /// domains or currencies, or two entries have the same effective date.
    pub fn new(mut entries: Vec<(Date, CovenantValue)>) -> Result<Self> {
        entries.sort_by_key(|(d, _)| *d);
        if let Some((_, first)) = entries.first() {
            for (_, value) in &entries {
                value.validate()?;
                if !first.same_domain(value) {
                    return Err(Error::Validation(
                        "threshold schedule entries must share the same value domain and currency"
                            .into(),
                    ));
                }
            }
        }
        for pair in entries.windows(2) {
            if pair[0].0 == pair[1].0 {
                return Err(Error::Validation(format!(
                    "threshold schedule contains duplicate date {}",
                    pair[0].0
                )));
            }
        }
        Ok(Self(entries))
    }

    /// Effective-date / threshold entries in ascending date order.
    #[must_use]
    pub fn entries(&self) -> &[(Date, CovenantValue)] {
        &self.0
    }

    /// Threshold in force on `test_date`: the last entry whose effective date
    /// is on or before it, or `None` when no entry has taken effect yet.
    ///
    /// # Arguments
    ///
    /// * `test_date` - Covenant test date for which the latest effective
    ///   threshold on or before that date is required.
    #[must_use]
    pub fn threshold_for(&self, test_date: Date) -> Option<CovenantValue> {
        debug_assert!(
            self.0.windows(2).all(|w| w[0].0 <= w[1].0),
            "ThresholdSchedule entries must be sorted by date ascending"
        );
        self.0
            .partition_point(|(d, _)| *d <= test_date)
            .checked_sub(1)
            .map(|i| self.0[i].1)
    }

    /// Parse and validate a `ThresholdSchedule` from strict JSON text.
    ///
    /// # Arguments
    ///
    /// * `json` - UTF-8 JSON array of `[iso_date, threshold]` pairs.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] on duplicate keys, invalid entries, duplicate
    /// dates, or mixed domains/currencies.
    pub fn from_json(json: &str) -> Result<Self> {
        parse_strict_json(json, "ThresholdSchedule")
    }

    /// Serialize this threshold schedule to canonical JSON text.
    ///
    /// # Errors
    ///
    /// Returns an error if canonical serialization fails.
    pub fn to_json(&self) -> Result<String> {
        to_canonical_json_string(self)
    }
}
