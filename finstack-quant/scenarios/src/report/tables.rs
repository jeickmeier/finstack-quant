//! Tabular projections for scenario execution reports.

use super::application::ApplicationReport;
use super::changes::{AppliedShockTarget, ScenarioMarketTarget, ShockMagnitude};
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};

impl ScenarioMarketTarget {
    /// Wire kind of the target and, for a curve, its curve-family label, as
    /// used by the report's table projections.
    fn table_kind(&self) -> finstack_quant_core::Result<(&'static str, Option<String>)> {
        Ok(match self {
            Self::Curve { curve_kind, .. } => (
                "curve",
                Some(finstack_quant_core::wire::serde_label(curve_kind)?),
            ),
            Self::VolatilityIndex { .. } => ("volatility_index", None),
            Self::BaseCorrelation { .. } => ("base_correlation", None),
            Self::VolSurface { .. } => ("vol_surface", None),
            Self::EquityPrice { .. } => ("equity_price", None),
            Self::Fx { .. } => ("fx", None),
        })
    }
}

impl ApplicationReport {
    /// Project one summary row of operation counts and change flags.
    ///
    /// Counts are signed 64-bit integers, capped at `i64::MAX`. The row
    /// records applied effects, user and expanded operations, warnings,
    /// as-of and all-dirty flags, shock count, changed and unchanged actions,
    /// and the individual changed effects, including canceled effects.
    ///
    /// # Errors
    ///
    /// Returns an error if the projected columns fail table-envelope validation.
    pub fn to_table(&self) -> finstack_quant_core::Result<TableEnvelope> {
        let count = |name, n| {
            TableColumn::new(
                name,
                TableColumnData::Int64(vec![i64::try_from(n).unwrap_or(i64::MAX)]),
            )
        };
        let boolean = |name, value| TableColumn::new(name, TableColumnData::Boolean(vec![value]));
        let columns = vec![
            count("operations_applied", self.operations_applied),
            count("user_operations", self.user_operations),
            count("expanded_operations", self.expanded_operations),
            count("warning_count", self.warning_count()),
            boolean("as_of_changed", self.changes.as_of_changed),
            boolean("all_dirty", self.changes.all_dirty),
            count("shock_count", self.applied_shocks.len()),
            count("changed_actions", self.changed_actions),
            count("unchanged_actions", self.unchanged_actions),
            count("changed_effects", self.changed_effects),
        ];
        TableEnvelope::new(columns, Default::default())
    }

    /// Project changed market targets in change-manifest order.
    ///
    /// Columns contain the target's wire kind, display identifier, and
    /// curve kind where applicable. All columns are nullable strings.
    ///
    /// # Errors
    ///
    /// Returns an error if a curve-kind label cannot be encoded or the
    /// projected columns fail table-envelope validation.
    pub fn to_changes_table(&self) -> finstack_quant_core::Result<TableEnvelope> {
        let targets = &self.changes.market_targets;
        let mut kinds = Vec::with_capacity(targets.len());
        let mut ids = Vec::with_capacity(targets.len());
        let mut curve_kinds = Vec::with_capacity(targets.len());
        for target in targets {
            let (kind, curve_kind) = target.table_kind()?;
            kinds.push(Some(kind.to_owned()));
            ids.push(Some(target.id_label()));
            curve_kinds.push(curve_kind);
        }
        let columns = vec![
            TableColumn::new("kind", TableColumnData::NullableString(kinds)),
            TableColumn::new("id", TableColumnData::NullableString(ids)),
            TableColumn::new("curve_kind", TableColumnData::NullableString(curve_kinds)),
        ];
        TableEnvelope::new(columns, Default::default())
    }

    /// Project the applied shocks, one row per delivered size, in application order.
    ///
    /// A node shock rebuilt in one step ([`ShockMagnitude::Nodes`]) gives one
    /// row per requested node, and an instrument shock one row per changed
    /// inventory index; every other shock gives one row.
    ///
    /// Columns:
    /// - `shock_index` - zero-based position of the shock in
    ///   [`Self::applied_shocks`], shared by the rows it produced;
    /// - `scope` - `"market"` or `"instruments"`;
    /// - `target_kind`, `target_id`, `curve_kind` - the market target's wire
    ///   kind, identifier and curve family (null where not applicable);
    /// - `instrument_index` - zero-based inventory index for an instrument
    ///   shock, null for a market shock;
    /// - `shape` - the [`ShockMagnitude`] kind (`uniform`, `key_rate`, `nodes`,
    ///   `equity`, `fx`, `vol_bucket`, `detachment_bucket`, `collateral_assumptions`)
    ///   or the hazard basis
    ///   (`refit_original` denotes zero spread shock to original observations,
    ///   `frozen_recovery` and `recovery_replay` assign absolute recoveries);
    /// - `time_years` - knot time of a key-rate bump on the curve's own time
    ///   axis, null otherwise;
    /// - `tenor` - requested node tenor of a `nodes` shock, null otherwise;
    /// - `value` and `unit` - the delivered size and its unit (`bp`,
    ///   `percent`, `absolute`), or the number of `selected_models` for
    ///   `collateral_assumptions` (the report preserves both specifications);
    /// - `level_before`, `level_after` - stored scalar level around a scalar
    ///   price shock, null otherwise.
    ///
    /// # Errors
    ///
    /// Returns an error if a label cannot be encoded, an inventory index
    /// exceeds `u32::MAX`, or the projected columns fail table-envelope
    /// validation.
    pub fn to_shocks_table(&self) -> finstack_quant_core::Result<TableEnvelope> {
        Self::shocks_table(&self.applied_shocks)
    }

    pub(crate) fn shocks_table(
        shocks: &[crate::AppliedShock],
    ) -> finstack_quant_core::Result<TableEnvelope> {
        let label = finstack_quant_core::wire::serde_label;
        let index = |value: usize| {
            u32::try_from(value).map_err(|_| {
                finstack_quant_core::Error::Validation("shock index exceeds u32::MAX".into())
            })
        };
        let mut shock_index = Vec::new();
        let mut scope = Vec::new();
        let mut target_kind = Vec::new();
        let mut target_id = Vec::new();
        let mut curve_kind = Vec::new();
        let mut instrument_index = Vec::new();
        let mut shape = Vec::new();
        let mut time_years = Vec::new();
        let mut tenor = Vec::new();
        let mut value = Vec::new();
        let mut unit = Vec::new();
        let mut level_before = Vec::new();
        let mut level_after = Vec::new();
        /// One delivered size: key-rate knot time, node tenor and value.
        struct Size {
            time_years: Option<f64>,
            tenor: Option<String>,
            value: f64,
        }
        /// One row target: market kind and curve family, or an inventory index.
        struct Target {
            scope: &'static str,
            kind: Option<String>,
            curve_kind: Option<String>,
            instrument_index: Option<u32>,
        }
        let size = |time_years, tenor, value| Size {
            time_years,
            tenor,
            value,
        };
        for (position, shock) in shocks.iter().enumerate() {
            let (shock_shape, sizes) = match &shock.shock {
                ShockMagnitude::Equity(delivery) => {
                    ("equity", vec![size(None, None, delivery.value)])
                }
                ShockMagnitude::Fx(delivery) => ("fx", vec![size(None, None, delivery.value)]),
                ShockMagnitude::HazardReplay { action } => match action {
                    crate::HazardAction::RefitOriginal { .. } => {
                        ("refit_original", vec![size(None, None, 0.0)])
                    }
                    crate::HazardAction::RecoveryReplay { recovery_rate, .. } => {
                        ("recovery_replay", vec![size(None, None, *recovery_rate)])
                    }
                    crate::HazardAction::FrozenRecovery { recovery_rate } => {
                        ("frozen_recovery", vec![size(None, None, *recovery_rate)])
                    }
                },
                ShockMagnitude::CollateralAssumptions { changes } => {
                    let sizes = changes
                        .first()
                        .map(|change| {
                            let models = &change.after;
                            let count = u32::from(models.prepayment.is_some())
                                + u32::from(models.default.is_some())
                                + u32::from(models.recovery.is_some());
                            size(None, None, f64::from(count))
                        })
                        .into_iter()
                        .collect();
                    ("collateral_assumptions", sizes)
                }
                ShockMagnitude::Uniform { value, .. } => {
                    ("uniform", vec![size(None, None, *value)])
                }
                ShockMagnitude::KeyRate {
                    time_years, value, ..
                } => ("key_rate", vec![size(Some(*time_years), None, *value)]),
                ShockMagnitude::Nodes { nodes, .. } => (
                    "nodes",
                    nodes
                        .iter()
                        .map(|node| size(None, Some(node.tenor.clone()), node.value))
                        .collect(),
                ),
                ShockMagnitude::VolBucket { value, .. } => {
                    ("vol_bucket", vec![size(None, None, *value)])
                }
                ShockMagnitude::BaseCorrelation {
                    value,
                    detachments_bp,
                    ..
                } => {
                    let shape = if detachments_bp.is_some() {
                        "detachment_bucket"
                    } else {
                        "uniform"
                    };
                    (shape, vec![size(None, None, *value)])
                }
            };
            let shock_unit = match &shock.shock {
                ShockMagnitude::Equity(delivery) => label(&delivery.unit)?,
                ShockMagnitude::Fx(delivery) => label(&delivery.unit)?,
                ShockMagnitude::HazardReplay { action } => if action.recovery().is_some() {
                    "absolute"
                } else {
                    "bp"
                }
                .to_owned(),
                ShockMagnitude::CollateralAssumptions { .. } => "selected_models".to_owned(),
                ShockMagnitude::Uniform { unit, .. }
                | ShockMagnitude::KeyRate { unit, .. }
                | ShockMagnitude::Nodes { unit, .. }
                | ShockMagnitude::VolBucket { unit, .. }
                | ShockMagnitude::BaseCorrelation { unit, .. } => label(unit)?,
            };
            let (id, targets) = match &shock.applies_to {
                AppliedShockTarget::Market { target } => {
                    let (kind, family) = target.table_kind()?;
                    (
                        Some(target.id_label()),
                        vec![Target {
                            scope: "market",
                            kind: Some(kind.to_owned()),
                            curve_kind: family,
                            instrument_index: None,
                        }],
                    )
                }
                AppliedShockTarget::Instruments { indices, .. } => (
                    None,
                    indices
                        .iter()
                        .map(|&i| {
                            Ok(Target {
                                scope: "instruments",
                                kind: None,
                                curve_kind: None,
                                instrument_index: Some(index(i)?),
                            })
                        })
                        .collect::<finstack_quant_core::Result<Vec<_>>>()?,
                ),
            };
            for target in &targets {
                for row in &sizes {
                    shock_index.push(index(position)?);
                    scope.push(target.scope.to_owned());
                    target_kind.push(target.kind.clone());
                    target_id.push(id.clone());
                    curve_kind.push(target.curve_kind.clone());
                    instrument_index.push(target.instrument_index);
                    shape.push(shock_shape.to_owned());
                    time_years.push(row.time_years);
                    tenor.push(row.tenor.clone());
                    value.push(row.value);
                    unit.push(shock_unit.clone());
                    level_before.push(shock.level_change.map(|level| level.before));
                    level_after.push(shock.level_change.map(|level| level.after));
                }
            }
        }
        let columns = vec![
            TableColumn::new("shock_index", TableColumnData::UInt32(shock_index)),
            TableColumn::new("scope", TableColumnData::String(scope)),
            TableColumn::new("target_kind", TableColumnData::NullableString(target_kind)),
            TableColumn::new("target_id", TableColumnData::NullableString(target_id)),
            TableColumn::new("curve_kind", TableColumnData::NullableString(curve_kind)),
            TableColumn::new(
                "instrument_index",
                TableColumnData::NullableUInt32(instrument_index),
            ),
            TableColumn::new("shape", TableColumnData::String(shape)),
            TableColumn::new("time_years", TableColumnData::NullableFloat64(time_years)),
            TableColumn::new("tenor", TableColumnData::NullableString(tenor)),
            TableColumn::new("value", TableColumnData::Float64(value)),
            TableColumn::new("unit", TableColumnData::String(unit)),
            TableColumn::new(
                "level_before",
                TableColumnData::NullableFloat64(level_before),
            ),
            TableColumn::new("level_after", TableColumnData::NullableFloat64(level_after)),
        ];
        TableEnvelope::new(columns, Default::default())
    }

    /// Project time-roll carry, one row per admitted slot and native currency.
    ///
    /// Rows follow inventory order. The `amount` column contains native carry
    /// without FX translation. Consult `time_roll.coverage` for lot identity,
    /// failed slots and exact decimal values. Empty results retain the schema.
    ///
    /// # Errors
    ///
    /// Returns an error if the projected columns fail table-envelope validation.
    pub fn to_carry_table(&self) -> finstack_quant_core::Result<TableEnvelope> {
        let mut ids = Vec::new();
        let mut amounts = Vec::new();
        let mut currencies = Vec::new();
        if let Some(roll) = &self.time_roll {
            for (instrument_id, money) in &roll.instrument_carry {
                ids.push(instrument_id.clone());
                amounts.push(money.amount());
                currencies.push(money.currency().to_string());
            }
        }
        let columns = vec![
            TableColumn::new("instrument_id", TableColumnData::String(ids)),
            TableColumn::new("amount", TableColumnData::Float64(amounts)),
            TableColumn::new("currency", TableColumnData::String(currencies)),
        ];
        TableEnvelope::new(columns, Default::default())
    }

    /// Project the nonfatal warnings, one row per warning, in emission order.
    ///
    /// Columns: `kind` (the warning's wire tag, see [`Warning::kind`](crate::Warning::kind)),
    /// `target` (the identifier it is about, see [`Warning::target`](crate::Warning::target); null
    /// when it names no single object) and `message` (its display text).
    ///
    /// # Errors
    ///
    /// Returns an error if the projected columns fail table-envelope validation.
    pub fn to_warnings_table(&self) -> finstack_quant_core::Result<TableEnvelope> {
        let warnings = &self.warnings;
        let columns = vec![
            TableColumn::new(
                "kind",
                TableColumnData::String(warnings.iter().map(|w| w.kind().to_owned()).collect()),
            ),
            TableColumn::new(
                "target",
                TableColumnData::NullableString(
                    warnings
                        .iter()
                        .map(|w| w.target().map(str::to_owned))
                        .collect(),
                ),
            ),
            TableColumn::new(
                "message",
                TableColumnData::String(warnings.iter().map(ToString::to_string).collect()),
            ),
        ];
        TableEnvelope::new(columns, Default::default())
    }
}
