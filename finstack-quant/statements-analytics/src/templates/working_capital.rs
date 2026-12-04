//! Build-time three-driver working-capital schedule template (DSO / DIO / DPO).
//!
//! Inserts calculated balance-sheet nodes for accounts receivable, inventory,
//! accounts payable, and net working capital (`AR + Inventory - AP`), together
//! with the period-over-period change in net working capital (`change_in_nwc`,
//! where a positive value represents a working-capital build / cash outflow).

use super::fmt_f64;
use finstack_quant_core::dates::PeriodKind;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::types::{AmountOrScalar, NodeSpec, NodeType, RollupMethod};
use finstack_quant_statements::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

fn default_ar_node() -> String {
    "accounts_receivable".to_string()
}

fn default_inventory_node() -> String {
    "inventory".to_string()
}

fn default_ap_node() -> String {
    "accounts_payable".to_string()
}

fn default_nwc_node() -> String {
    "net_working_capital".to_string()
}

fn default_change_in_nwc_node() -> String {
    "change_in_nwc".to_string()
}

fn default_days_basis() -> f64 {
    365.0
}

/// Specification for [`add_working_capital_schedule`].
///
/// Balances are calculated from annualized period flows using the model's
/// uniform period frequency (`Annual` = 1, `SemiAnnual` = 2, `Quarterly` = 4,
/// `Monthly` = 12) and `days_basis` (default `365.0`):
///
/// - `ar = (revenue * periods_per_year) * (dso / days_basis)`
/// - `inventory = (cogs * periods_per_year) * (dio / days_basis)`
/// - `ap = (cogs * periods_per_year) * (dpo / days_basis)`
/// - `nwc = ar + inventory - ap`
/// - `change_in_nwc = nwc - prior_nwc` (positive = cash outflow)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct WorkingCapitalSpec {
    /// Statement node ID holding per-period revenue (positive flow).
    pub revenue_node: String,
    /// Statement node ID holding per-period cost of goods sold (positive flow).
    pub cogs_node: String,
    /// Statement node ID holding Days Sales Outstanding (DSO), in days.
    pub dso_node: String,
    /// Statement node ID holding Days Inventory Outstanding (DIO), in days.
    pub dio_node: String,
    /// Statement node ID holding Days Payable Outstanding (DPO), in days.
    pub dpo_node: String,
    /// Output node ID for period-end Accounts Receivable.
    #[serde(default = "default_ar_node")]
    pub ar_node: String,
    /// Output node ID for period-end Inventory.
    #[serde(default = "default_inventory_node")]
    pub inventory_node: String,
    /// Output node ID for period-end Accounts Payable.
    #[serde(default = "default_ap_node")]
    pub ap_node: String,
    /// Output node ID for period-end Net Working Capital (`AR + Inventory - AP`).
    #[serde(default = "default_nwc_node")]
    pub nwc_node: String,
    /// Output node ID for per-period change in Net Working Capital
    /// (`NWC - prior NWC`; positive denotes a cash outflow / NWC build).
    #[serde(default = "default_change_in_nwc_node")]
    pub change_in_nwc_node: String,
    /// Optional opening Net Working Capital immediately prior to the first model
    /// period, in the same currency or scalar unit as `revenue_node` and `cogs_node`.
    /// When `None`, the opening balance defaults to zero.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opening_nwc: Option<AmountOrScalar>,
    /// Annual day-count basis used to scale annualized flows into balances
    /// (must be finite and positive; defaults to `365.0`).
    #[serde(default = "default_days_basis")]
    pub days_basis: f64,
}

impl WorkingCapitalSpec {
    /// Conventional working-capital node bindings (`revenue`, `cogs`, `dso`,
    /// `dio`, `dpo` → `accounts_receivable`, `inventory`, `accounts_payable`,
    /// `net_working_capital`, `change_in_nwc`) with a 365-day basis and zero
    /// opening balance.
    #[must_use]
    pub fn standard() -> Self {
        Self {
            revenue_node: "revenue".to_string(),
            cogs_node: "cogs".to_string(),
            dso_node: "dso".to_string(),
            dio_node: "dio".to_string(),
            dpo_node: "dpo".to_string(),
            ar_node: default_ar_node(),
            inventory_node: default_inventory_node(),
            ap_node: default_ap_node(),
            nwc_node: default_nwc_node(),
            change_in_nwc_node: default_change_in_nwc_node(),
            opening_nwc: None,
            days_basis: default_days_basis(),
        }
    }
}

impl Default for WorkingCapitalSpec {
    fn default() -> Self {
        Self::standard()
    }
}

/// Node identifiers created by [`add_working_capital_schedule`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct WorkingCapitalNodes {
    /// Period-end Accounts Receivable node ID.
    pub ar_node: String,
    /// Period-end Inventory node ID.
    pub inventory_node: String,
    /// Period-end Accounts Payable node ID.
    pub ap_node: String,
    /// Period-end Net Working Capital node ID (`AR + Inventory - AP`).
    pub nwc_node: String,
    /// Per-period change in Net Working Capital node ID.
    pub change_in_nwc_node: String,
}

fn periods_per_year(builder: &ModelBuilder) -> Result<f64> {
    let periods = builder.periods_slice();
    let first = periods.first().ok_or_else(|| {
        Error::invalid_input(
            "Working capital template requires periods to be configured on the ModelBuilder first",
        )
    })?;
    let kind = first.id.kind();
    if periods.iter().any(|p| p.id.kind() != kind) {
        return Err(Error::invalid_input(
            "Working capital template requires a uniform period cadence across the model",
        ));
    }
    match kind {
        PeriodKind::Annual => Ok(1.0),
        PeriodKind::SemiAnnual => Ok(2.0),
        PeriodKind::Quarterly => Ok(4.0),
        PeriodKind::Monthly => Ok(12.0),
        other => Err(Error::invalid_input(format!(
            "Working capital template supports Annual, SemiAnnual, Quarterly, or Monthly periods \
             (found {other:?})"
        ))),
    }
}

/// Add a DSO / DIO / DPO working-capital schedule to `builder`.
///
/// Inserts calculated balance-sheet nodes (`ar_node`, `inventory_node`,
/// `ap_node`, `nwc_node`) with [`RollupMethod::PeriodEnd`] and a cash-flow
/// change node (`change_in_nwc_node`) with [`RollupMethod::Sum`]. All formulas
/// preserve monetary currency units on monetary models and work identically on
/// scalar models.
///
/// # Arguments
/// * `builder` - Model builder whose periods have already been configured with
///   a uniform `Annual`, `SemiAnnual`, `Quarterly`, or `Monthly` cadence.
/// * `spec` - Input driver nodes (`revenue_node`, `cogs_node`, `dso_node`,
///   `dio_node`, `dpo_node`), output node names, optional opening NWC in model
///   units, and positive `days_basis` (typically `365.0`).
///
/// # Errors
/// Returns an invalid-input error if `builder` has no periods or an unsupported
/// / mixed period cadence, if `days_basis` is non-positive or non-finite, or if
/// any configured node identifier is empty or output identifiers collide.
pub fn add_working_capital_schedule(
    builder: &mut ModelBuilder,
    spec: &WorkingCapitalSpec,
) -> Result<WorkingCapitalNodes> {
    if !spec.days_basis.is_finite() || spec.days_basis <= 0.0 {
        return Err(Error::invalid_input(
            "Working capital days_basis must be finite and positive",
        ));
    }
    let all_nodes = [
        ("revenue_node", spec.revenue_node.as_str()),
        ("cogs_node", spec.cogs_node.as_str()),
        ("dso_node", spec.dso_node.as_str()),
        ("dio_node", spec.dio_node.as_str()),
        ("dpo_node", spec.dpo_node.as_str()),
        ("ar_node", spec.ar_node.as_str()),
        ("inventory_node", spec.inventory_node.as_str()),
        ("ap_node", spec.ap_node.as_str()),
        ("nwc_node", spec.nwc_node.as_str()),
        ("change_in_nwc_node", spec.change_in_nwc_node.as_str()),
    ];
    for (field, id) in all_nodes {
        if id.trim().is_empty() {
            return Err(Error::invalid_input(format!(
                "Working capital {field} must not be empty"
            )));
        }
    }
    let outputs = [
        spec.ar_node.as_str(),
        spec.inventory_node.as_str(),
        spec.ap_node.as_str(),
        spec.nwc_node.as_str(),
        spec.change_in_nwc_node.as_str(),
    ];
    let mut seen = HashSet::with_capacity(outputs.len());
    for id in outputs {
        if !seen.insert(id) {
            return Err(Error::invalid_input(format!(
                "Working capital output node '{id}' is duplicated"
            )));
        }
    }

    let ppy = periods_per_year(builder)?;
    let first_period_id = builder.periods_slice()[0].id;
    let ppy_lit = fmt_f64(ppy);
    let days_lit = fmt_f64(spec.days_basis);

    let ar_formula = format!(
        "({} * {}) * ({} / {})",
        spec.revenue_node, ppy_lit, spec.dso_node, days_lit
    );
    let inv_formula = format!(
        "({} * {}) * ({} / {})",
        spec.cogs_node, ppy_lit, spec.dio_node, days_lit
    );
    let ap_formula = format!(
        "({} * {}) * ({} / {})",
        spec.cogs_node, ppy_lit, spec.dpo_node, days_lit
    );
    let nwc_formula = format!(
        "{} + {} - {}",
        spec.ar_node, spec.inventory_node, spec.ap_node
    );

    let prior_nwc_expr = if let Some(opening) = spec.opening_nwc {
        let opening_id = format!("{}_opening", spec.nwc_node);
        builder.value(opening_id.as_str(), &[(first_period_id, opening)]);
        format!("coalesce(lag({}, 1), {})", spec.nwc_node, opening_id)
    } else {
        format!(
            "coalesce(lag({}, 1), {} * 0.0)",
            spec.nwc_node, spec.nwc_node
        )
    };
    let change_formula = format!("{} - {}", spec.nwc_node, prior_nwc_expr);

    builder.insert_node(
        NodeSpec::new(spec.ar_node.as_str(), NodeType::Calculated)
            .with_name("Accounts Receivable")
            .with_formula(ar_formula)
            .with_rollup(RollupMethod::PeriodEnd),
    );
    builder.insert_node(
        NodeSpec::new(spec.inventory_node.as_str(), NodeType::Calculated)
            .with_name("Inventory")
            .with_formula(inv_formula)
            .with_rollup(RollupMethod::PeriodEnd),
    );
    builder.insert_node(
        NodeSpec::new(spec.ap_node.as_str(), NodeType::Calculated)
            .with_name("Accounts Payable")
            .with_formula(ap_formula)
            .with_rollup(RollupMethod::PeriodEnd),
    );
    builder.insert_node(
        NodeSpec::new(spec.nwc_node.as_str(), NodeType::Calculated)
            .with_name("Net Working Capital")
            .with_formula(nwc_formula)
            .with_rollup(RollupMethod::PeriodEnd),
    );
    builder.insert_node(
        NodeSpec::new(spec.change_in_nwc_node.as_str(), NodeType::Calculated)
            .with_name("Change in Net Working Capital")
            .with_formula(change_formula)
            .with_rollup(RollupMethod::Sum),
    );

    Ok(WorkingCapitalNodes {
        ar_node: spec.ar_node.clone(),
        inventory_node: spec.inventory_node.clone(),
        ap_node: spec.ap_node.clone(),
        nwc_node: spec.nwc_node.clone(),
        change_in_nwc_node: spec.change_in_nwc_node.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::PeriodId;
    use finstack_quant_core::money::Money;
    use finstack_quant_statements::evaluator::Evaluator;

    #[test]
    fn quarterly_monetary_working_capital_schedule_computes_balances_and_delta_nwc() {
        let q1 = PeriodId::quarter(2025, 1).unwrap();
        let q2 = PeriodId::quarter(2025, 2).unwrap();
        let usd = |v: f64| Money::new(v, Currency::USD).unwrap();
        let mut builder = ModelBuilder::new("wc-monetary");
        builder.periods("2025Q1..Q2", None).unwrap();
        // Quarterly revenue = 91.25 -> annualized 365.0 -> 1.0 per DSO day.
        // Quarterly COGS = 45.625 -> annualized 182.5 -> 0.5 per DIO/DPO day.
        builder.value_money("revenue", &[(q1, usd(91.25)), (q2, usd(182.50))]);
        builder.value_money("cogs", &[(q1, usd(45.625)), (q2, usd(91.25))]);
        builder.value_scalar("dso", &[(q1, 45.0), (q2, 45.0)]);
        builder.value_scalar("dio", &[(q1, 60.0), (q2, 60.0)]);
        builder.value_scalar("dpo", &[(q1, 30.0), (q2, 30.0)]);

        let spec = WorkingCapitalSpec {
            opening_nwc: Some(AmountOrScalar::Amount(usd(50.0))),
            ..WorkingCapitalSpec::standard()
        };
        let nodes = add_working_capital_schedule(&mut builder, &spec).unwrap();
        let model = builder.build().unwrap();
        let results = Evaluator::new().evaluate(&model).unwrap();

        // Q1: AR = 45, Inv = 30, AP = 15 -> NWC = 60; delta = 60 - 50 = 10.
        assert!((results.get_money(&nodes.ar_node, &q1).unwrap().amount() - 45.0).abs() < 1e-9);
        assert!(
            (results
                .get_money(&nodes.inventory_node, &q1)
                .unwrap()
                .amount()
                - 30.0)
                .abs()
                < 1e-9
        );
        assert!((results.get_money(&nodes.ap_node, &q1).unwrap().amount() - 15.0).abs() < 1e-9);
        assert!((results.get_money(&nodes.nwc_node, &q1).unwrap().amount() - 60.0).abs() < 1e-9);
        assert!(
            (results
                .get_money(&nodes.change_in_nwc_node, &q1)
                .unwrap()
                .amount()
                - 10.0)
                .abs()
                < 1e-9
        );

        // Q2: revenue & cogs doubled -> AR = 90, Inv = 60, AP = 30 -> NWC = 120; delta = 60.
        assert!((results.get_money(&nodes.nwc_node, &q2).unwrap().amount() - 120.0).abs() < 1e-9);
        assert!(
            (results
                .get_money(&nodes.change_in_nwc_node, &q2)
                .unwrap()
                .amount()
                - 60.0)
                .abs()
                < 1e-9
        );
    }

    #[test]
    fn annual_scalar_working_capital_defaults_opening_to_zero_and_rejects_bad_days_basis() {
        let y1 = PeriodId::annual(2025).unwrap();
        let y2 = PeriodId::annual(2026).unwrap();
        let mut builder = ModelBuilder::new("wc-scalar");
        builder.periods("2025..2026", None).unwrap();
        builder.value_scalar("revenue", &[(y1, 365.0), (y2, 730.0)]);
        builder.value_scalar("cogs", &[(y1, 365.0), (y2, 730.0)]);
        builder.value_scalar("dso", &[(y1, 40.0), (y2, 40.0)]);
        builder.value_scalar("dio", &[(y1, 20.0), (y2, 20.0)]);
        builder.value_scalar("dpo", &[(y1, 30.0), (y2, 30.0)]);

        let bad = WorkingCapitalSpec {
            days_basis: 0.0,
            ..WorkingCapitalSpec::standard()
        };
        assert!(add_working_capital_schedule(&mut builder, &bad).is_err());

        let nodes =
            add_working_capital_schedule(&mut builder, &WorkingCapitalSpec::standard()).unwrap();
        let results = Evaluator::new()
            .evaluate(&builder.build().unwrap())
            .unwrap();
        // Y1 NWC = 40 + 20 - 30 = 30, opening = 0 -> delta = 30.
        // Y2 NWC = 80 + 40 - 60 = 60 -> delta = 30.
        assert!((results.get(&nodes.nwc_node, &y1).unwrap() - 30.0).abs() < 1e-9);
        assert!((results.get(&nodes.change_in_nwc_node, &y1).unwrap() - 30.0).abs() < 1e-9);
        assert!((results.get(&nodes.change_in_nwc_node, &y2).unwrap() - 30.0).abs() < 1e-9);
    }
}
