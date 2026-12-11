//! Date wire form: the `schemars` stand-in for `time::Date` fields.
//!
//! `time::Date` already serializes as an ISO `YYYY-MM-DD` string (core enables
//! `time`'s `serde-human-readable`), so date fields use plain serde and name
//! [`DateWire`] only in `#[schemars(with = …)]`.

use serde::{Deserialize, Serialize};
use time::Date;

/// ISO 8601 calendar date encoded as a `YYYY-MM-DD` JSON string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(transparent)]
#[schemars(transparent)]
pub struct DateWire(#[schemars(with = "String", extend("format" = "date"))] pub Date);
