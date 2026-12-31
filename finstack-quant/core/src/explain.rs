//! Opt-in, entry-bounded diagnostics. The cap bounds retained records, not
//! metadata bytes or underlying financial work. A trace is not replay evidence.

use crate::{Error, Result, currency::Currency, dates::Date};
use serde::{Deserialize, Serialize};

/// Optional capture with an explicit, portable entry budget.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct ExplainOpts {
    /// Whether the producer captures diagnostic records.
    pub enabled: bool,
    /// Maximum retained records for each trace, including merged traces.
    pub max_entries: u32,
}

impl ExplainOpts {
    /// Enable capture of up to 1,000 entries.
    pub fn enabled() -> Self {
        Self {
            enabled: true,
            max_entries: 1000,
        }
    }
}

/// An ordered, capped diagnostic trace with optional pricing reconciliation.
#[derive(Debug, Clone, schemars::JsonSchema)]
#[schemars(transparent)]
pub struct ExplanationTrace(TraceWire);

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
// Inline the private representation under the public wrapper definition.
#[schemars(inline)]
struct TraceWire {
    #[serde(rename = "type")]
    trace_type: String,
    max_entries: u32,
    entries: Vec<TraceEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    total_entries: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    unavailable_reason: Option<String>,
    truncated: bool,
}

impl ExplanationTrace {
    /// Start an empty trace with immutable type and capacity.
    ///
    /// # Arguments
    ///
    /// * `trace_type` - Nonblank producer label such as "pricing".
    /// * `max_entries` - Number of entries to retain. Zero records omissions only.
    pub fn new(trace_type: impl Into<String>, max_entries: u32) -> Result<Self> {
        let trace = Self(TraceWire {
            trace_type: trace_type.into(),
            max_entries,
            entries: vec![],
            total_entries: None,
            unavailable_reason: None,
            truncated: false,
        });
        trace.validate()?;
        Ok(trace)
    }

    fn validate(&self) -> Result<()> {
        let len = self.0.entries.len();
        if self.0.trace_type.trim().is_empty()
            || len > self.0.max_entries as usize
            || self.0.unavailable_reason.as_ref().is_some_and(|s| {
                s.trim().is_empty()
                    || len != 0
                    || self.0.truncated
                    || self.0.total_entries.is_some()
            })
            || self.0.total_entries.is_some_and(|n| {
                len != n.min(self.0.max_entries) as usize
                    || self.0.truncated != (n > self.0.max_entries)
            })
        {
            return Err(Error::Validation(
                "Inconsistent trace type, capacity or ledger status".into(),
            ));
        }
        Ok(())
    }

    /// Producer-defined trace type.
    pub fn get_trace_type(&self) -> &str {
        &self.0.trace_type
    }
    /// Admitted records in producer order.
    pub fn get_entries(&self) -> &[TraceEntry] {
        &self.0.entries
    }
    /// Reconciled pricing row count before truncation, when available.
    pub fn get_total_entries(&self) -> Option<u32> {
        self.0.total_entries
    }
    /// Optional pricing decomposition failure, outside the entry cap.
    pub fn get_unavailable_reason(&self) -> Option<&str> {
        self.0.unavailable_reason.as_deref()
    }
    /// True after any omission, including omissions in merged children.
    pub fn is_truncated(&self) -> bool {
        self.0.truncated
    }

    /// Capture optional detail after the underlying operation has succeeded.
    ///
    /// # Arguments
    ///
    /// * `detail` - Constructs diagnostic data only when space remains.
    ///   Required computation and validation must occur before this call.
    pub fn push(&mut self, detail: impl FnOnce() -> Result<TraceEntry>) -> Result<()> {
        if self.0.total_entries.is_some() || self.0.unavailable_reason.is_some() {
            return Err(Error::Validation(
                "Cannot extend a sealed pricing trace".into(),
            ));
        }
        if self.0.entries.len() == self.0.max_entries as usize {
            self.0.truncated = true;
        } else {
            let entry = detail()?;
            entry.validate()?;
            self.0
                .entries
                .try_reserve(1)
                .map_err(|e| Error::Internal(e.to_string()))?;
            self.0.entries.push(entry);
        }
        Ok(())
    }

    /// Append retained child entries in order and propagate omissions.
    ///
    /// # Arguments
    ///
    /// * `child` - Child trace to append under this trace's fixed cap.
    pub fn merge(&mut self, child: &Self) -> Result<()> {
        if self.0.total_entries.is_some() || self.0.unavailable_reason.is_some() {
            return Err(Error::Validation(
                "Cannot merge into a sealed pricing trace".into(),
            ));
        }
        let take = child
            .0
            .entries
            .len()
            .min(self.0.max_entries as usize - self.0.entries.len());
        self.0
            .entries
            .try_reserve(take)
            .map_err(|e| Error::Internal(e.to_string()))?;
        self.0.entries.extend_from_slice(&child.0.entries[..take]);
        self.0.truncated |= child.0.truncated || take < child.0.entries.len();
        Ok(())
    }

    /// Seal a pricing trace after reconciliation or optional decomposition failure.
    ///
    /// # Arguments
    ///
    /// * `outcome` - Full reconciled row count before truncation or a nonblank
    ///   reason why the already-priced instrument has no decomposition.
    pub fn finish_pricing(mut self, outcome: std::result::Result<usize, String>) -> Result<Self> {
        if self.0.total_entries.is_some() || self.0.unavailable_reason.is_some() {
            return Err(Error::Validation("Pricing trace already sealed".into()));
        }
        match outcome {
            Ok(n) => {
                self.0.total_entries = Some(
                    u32::try_from(n)
                        .map_err(|_| Error::Internal("Trace count exceeds u32".into()))?,
                )
            }
            Err(reason) => self.0.unavailable_reason = Some(reason),
        }
        self.validate()?;
        Ok(self)
    }
}

/// Projected amounts in major currency units, independent of exact owner records.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CashflowProjection {
    /// Payment date in the supported calendar range.
    #[schemars(with = "crate::wire::DateWire")]
    #[serde(deserialize_with = "crate::wire::DateWire::deserialize_date")]
    pub date: Date,
    /// Finite cash amount in major cashflow currency units.
    pub cashflow_amount: f64,
    /// Currency of the cashflow.
    pub cashflow_currency: Currency,
    /// Positive finite discount factor to payment, or `None` for excluded rows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discount_factor: Option<f64>,
    /// Finite projected present value in major PV currency units.
    pub pv_amount: f64,
    /// Currency of the present value.
    pub pv_currency: Currency,
    /// Nonblank discount curve identifier.
    pub curve_id: String,
    /// Optional conditional survival to payment as a fraction in `[0, 1]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub survival_probability: Option<f64>,
}

/// A checked diagnostic record. Cashflow views do not reconstruct exact money.
#[derive(Debug, Clone, schemars::JsonSchema)]
#[schemars(transparent)]
pub struct TraceEntry(EntryWire);

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[schemars(inline)]
enum EntryWire {
    /// A validated projection of a pricing row.
    #[serde(rename = "cashflow_pv")]
    CashflowPV(CashflowProjection),
    /// Nonblank step label and description with optional opaque JSON.
    ComputationStep {
        /// Producer step label.
        name: String,
        /// Human-readable description of the step.
        description: String,
        /// Optional JSON detail.
        #[serde(skip_serializing_if = "Option::is_none")]
        metadata: Option<serde_json::Value>,
    },
}

impl TraceEntry {
    /// Check a pricing projection independently of its owner's reconciliation.
    ///
    /// # Arguments
    ///
    /// * `row` - Projected amounts, currencies and curve observations at payment.
    pub fn cashflow_pv(row: CashflowProjection) -> Result<Self> {
        let entry = Self(EntryWire::CashflowPV(row));
        entry.validate()?;
        Ok(entry)
    }

    /// Build a named diagnostic step.
    ///
    /// # Arguments
    ///
    /// * `name` - Nonblank label identifying the computation.
    /// * `description` - Nonblank description of this individual step.
    /// * `metadata` - Optional opaque JSON supplied by the producer.
    pub fn step(
        name: impl Into<String>,
        description: impl Into<String>,
        metadata: Option<serde_json::Value>,
    ) -> Result<Self> {
        let entry = Self(EntryWire::ComputationStep {
            name: name.into(),
            description: description.into(),
            metadata,
        });
        entry.validate()?;
        Ok(entry)
    }

    fn validate(&self) -> Result<()> {
        let valid = match &self.0 {
            EntryWire::CashflowPV(row) => {
                row.cashflow_amount.is_finite()
                    && row.pv_amount.is_finite()
                    && row
                        .discount_factor
                        .is_none_or(|df| df.is_finite() && df > 0.0)
                    && !row.curve_id.trim().is_empty()
                    && (-9999..=9999).contains(&row.date.year())
                    && row
                        .survival_probability
                        .is_none_or(|v| (0.0..=1.0).contains(&v))
            }
            EntryWire::ComputationStep {
                name, description, ..
            } => !name.trim().is_empty() && !description.trim().is_empty(),
        };
        if valid {
            Ok(())
        } else {
            Err(Error::Validation("Invalid diagnostic trace entry".into()))
        }
    }

    /// Inspect an admitted computation step's name, description and metadata.
    pub fn get_step(&self) -> Option<(&str, &str, Option<&serde_json::Value>)> {
        match &self.0 {
            EntryWire::ComputationStep {
                name,
                description,
                metadata,
            } => Some((name, description, metadata.as_ref())),
            EntryWire::CashflowPV(_) => None,
        }
    }

    /// Inspect an admitted payment projection.
    pub fn get_cashflow(&self) -> Option<&CashflowProjection> {
        match &self.0 {
            EntryWire::CashflowPV(row) => Some(row),
            EntryWire::ComputationStep { .. } => None,
        }
    }
}

// Private wire forms keep unchecked values out of both public APIs.
macro_rules! checked_trace {
    ($ty:ident) => {
        impl Serialize for $ty {
            fn serialize<S: serde::Serializer>(
                &self,
                serializer: S,
            ) -> std::result::Result<S::Ok, S::Error> {
                self.validate().map_err(serde::ser::Error::custom)?;
                self.0.serialize(serializer)
            }
        }
        impl<'de> Deserialize<'de> for $ty {
            fn deserialize<D: serde::Deserializer<'de>>(
                deserializer: D,
            ) -> std::result::Result<Self, D::Error> {
                let value = Self(Deserialize::deserialize(deserializer)?);
                value.validate().map_err(serde::de::Error::custom)?;
                Ok(value)
            }
        }
    };
}
checked_trace!(ExplanationTrace);
checked_trace!(TraceEntry);
