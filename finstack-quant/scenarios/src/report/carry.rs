//! Inventory-level coverage, portfolio sizing and native carry evidence.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_core::wire::DecimalWire;
use indexmap::IndexMap;

/// Portfolio-owner sizing for one exact inventory occurrence.
#[derive(
    Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct CarryPosition {
    /// Unique portfolio lot identifier.
    pub position_id: String,
    /// Deal identity expected at this slot.
    pub instrument_id: String,
    /// Signed units of the embedded deal after percentage normalization.
    pub scale: DecimalWire,
}

/// Status of an optional carry measurement.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CarryStatus {
    /// No carry was elected on an advancing roll.
    Skipped,
    /// The date did not change and no pricing was performed.
    Identity,
    /// Every requested row was admitted, including an explicitly empty inventory.
    Complete,
    /// One or more rows failed. Totals are subtotals of admitted rows only.
    Incomplete,
}

/// First failure excluding this entire slot from the native totals.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CarryStage {
    /// Opening strict PV-only valuation or position scaling.
    OpeningPrice,
    /// Strict closing PV-only valuation.
    ClosingPrice,
    /// Horizon observation state or signed payments.
    Settlement,
    /// Incomparable marks, position sizing or row arithmetic.
    Measurement,
    /// Adding the complete row would lose a required currency digit.
    Aggregation,
}

/// Evidence retained in original slot order, including rejected occurrences.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CarryRow {
    /// Zero-based occurrence in the supplied inventory.
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32")]
    pub slot: usize,
    /// Instrument identifier. Repeated identifiers remain separate rows.
    pub instrument_id: String,
    /// Portfolio identity and signed size. Absent for a standalone embedded deal.
    pub position: Option<CarryPosition>,
    /// Signed opening product mark when available.
    pub opening: Option<Money>,
    /// Signed product mark at the requested closing date, after applying the settlement cut.
    pub closing: Option<Money>,
    /// Period cash by reported currency. Deliverable FX retains both native legs.
    pub cash: IndexMap<Currency, Money>,
    /// Mark movement plus eligible cash in each currency for an admitted row.
    pub carry: IndexMap<Currency, Money>,
    /// First failed stage, absent only for an admitted row.
    pub failure: Option<CarryStage>,
}

/// Scope and outcome of a single optional carry measurement.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CarryCoverage {
    /// Whether measurement ran and all slots were admitted.
    pub status: CarryStatus,
    /// Number of inventory slots submitted for measurement.
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32")]
    pub requested: usize,
    /// Number of slots contributing to totals.
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32")]
    pub successful: usize,
    /// Number of slots excluded from every currency.
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32")]
    pub failed: usize,
    /// Indexed evidence for every requested slot.
    pub rows: Vec<CarryRow>,
}

impl CarryCoverage {
    /// No measurement was requested on this advancing roll.
    #[must_use]
    pub fn skipped() -> Self {
        Self {
            status: CarryStatus::Skipped,
            requested: 0,
            successful: 0,
            failed: 0,
            rows: Vec::new(),
        }
    }

    /// Identity date with no endpoint pricing or payment collection.
    #[must_use]
    pub fn identity() -> Self {
        Self {
            status: CarryStatus::Identity,
            ..Self::skipped()
        }
    }
}
