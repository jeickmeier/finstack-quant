//! Build-time leveraged cash-tax schedule template (IRC §163(j) interest
//! limitation and §172 NOL carryforward corkscrews).
//!
//! Builds pure-DSL nodes modeling interest deductibility caps, disallowed
//! interest carryforwards, net operating loss (NOL) generation and capped
//! utilization, taxable income, and cash income taxes. Both carryforward
//! roll-forwards articulate cleanly with [`crate::extensions::CorkscrewExtension`].

use super::fmt_f64;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::types::{AmountOrScalar, NodeSpec, NodeType, RollupMethod};
use finstack_quant_statements::{Error, Result};
use serde::{Deserialize, Serialize};

fn default_interest_limit_fraction() -> f64 {
    0.30
}

fn default_nol_utilization_cap_fraction() -> f64 {
    0.80
}

/// Configuration for [`add_leveraged_tax_schedule`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LeveragedTaxSpec {
    /// Statement node ID holding operating income (EBIT) before interest expense.
    pub ebit_node: String,
    /// Statement node ID holding total tax-relevant interest expense (positive outflow).
    pub interest_expense_node: String,
    /// Statement node ID holding Adjusted Taxable Income (ATI) used as the base
    /// for the §163(j) interest deductibility cap (e.g., `"ebitda"` or `"ebit"`).
    pub ati_node: String,
    /// Maximum deductible interest as a decimal share of positive ATI
    /// (e.g., `0.30` for 30% under US IRC §163(j); must lie in `[0.0, 1.0]`).
    #[serde(default = "default_interest_limit_fraction")]
    pub interest_limit_fraction: f64,
    /// Maximum decimal share of positive pre-NOL taxable income offsettable by
    /// NOL carryforwards (e.g., `0.80` for 80% under post-TCJA US IRC §172;
    /// must lie in `[0.0, 1.0]`).
    #[serde(default = "default_nol_utilization_cap_fraction")]
    pub nol_utilization_cap_fraction: f64,
    /// Statutory cash income tax rate in decimal form (e.g., `0.21` for 21%;
    /// must lie in `[0.0, 1.0]`).
    pub statutory_tax_rate: f64,
    /// Optional opening disallowed-interest carryforward entering the first
    /// model period, in the same currency or scalar unit as `interest_expense_node`.
    /// Defaults to zero when `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opening_disallowed_interest: Option<AmountOrScalar>,
    /// Optional opening NOL carryforward entering the first model period, in
    /// the same currency or scalar unit as `ebit_node`. Defaults to zero when `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opening_nol: Option<AmountOrScalar>,
    /// Optional node-ID prefix for multi-entity schedules. When `None`,
    /// standard unprefixed IDs (`cash_taxes`, `taxable_income`, `nol_end`, ...)
    /// are generated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
}

impl LeveragedTaxSpec {
    /// Standard US leveraged corporate tax specification reading `ebit`,
    /// `interest_expense`, and `ebitda` (as ATI) with a 30% §163(j) cap and
    /// 80% §172 NOL utilization cap at the supplied `statutory_tax_rate`.
    ///
    /// # Arguments
    /// * `statutory_tax_rate` - Statutory tax rate in decimal form (e.g., `0.21`).
    #[must_use]
    pub fn standard(statutory_tax_rate: f64) -> Self {
        Self {
            ebit_node: "ebit".to_string(),
            interest_expense_node: "interest_expense".to_string(),
            ati_node: "ebitda".to_string(),
            interest_limit_fraction: default_interest_limit_fraction(),
            nol_utilization_cap_fraction: default_nol_utilization_cap_fraction(),
            statutory_tax_rate,
            opening_disallowed_interest: None,
            opening_nol: None,
            prefix: None,
        }
    }
}

/// Node identifiers created by [`add_leveraged_tax_schedule`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LeveragedTaxNodes {
    /// Period §163(j) interest deductibility ceiling (`max(ati, 0) * interest_limit_fraction`).
    pub interest_deduction_cap: String,
    /// Beginning disallowed-interest carryforward balance.
    pub disallowed_interest_beg: String,
    /// Current-period interest expense disallowed above the §163(j) cap.
    pub disallowed_interest_added: String,
    /// Prior disallowed-interest carryforward utilized against excess cap headroom.
    pub disallowed_interest_utilized: String,
    /// Ending disallowed-interest carryforward balance (`beg + added - utilized`).
    pub disallowed_interest_end: String,
    /// Total interest deducted for tax purposes in the period.
    pub deductible_interest: String,
    /// Pre-NOL tax-basis earnings before taxes (`ebit - deductible_interest`).
    pub ebt_before_nol: String,
    /// Beginning NOL carryforward balance.
    pub nol_beg: String,
    /// New NOL generated when `ebt_before_nol < 0` (positive balance addition).
    pub nol_generated: String,
    /// NOL carryforward utilized against positive `ebt_before_nol`, capped by
    /// `nol_utilization_cap_fraction`.
    pub nol_utilized: String,
    /// Ending NOL carryforward balance (`beg + generated - utilized`).
    pub nol_end: String,
    /// Final positive taxable income after NOL utilization.
    pub taxable_income: String,
    /// Cash income taxes payable (`taxable_income * statutory_tax_rate`).
    pub cash_taxes: String,
}

fn qualify(prefix: Option<&str>, base: &str) -> String {
    match prefix {
        Some(p) => format!("{p}_{base}"),
        None => base.to_string(),
    }
}

fn validate_unit_fraction(name: &str, value: f64) -> Result<()> {
    if !value.is_finite() || !(0.0..=1.0).contains(&value) {
        return Err(Error::invalid_input(format!(
            "Leveraged tax {name} must be finite and between 0.0 and 1.0 (got {value})"
        )));
    }
    Ok(())
}

/// Add a §163(j) interest-limitation and NOL carryforward cash-tax schedule to
/// `builder`.
///
/// Inserts pure-DSL nodes preserving monetary currency units on monetary models
/// and working identically on scalar models. Both `disallowed_interest_end` and
/// `nol_end` articulate as exact roll-forwards (`beg + added/generated - utilized`)
/// suitable for [`crate::extensions::CorkscrewExtension`].
///
/// # Arguments
/// * `builder` - Model builder whose periods have already been configured.
/// * `spec` - Operating income, interest, ATI base, §163(j) cap percentage,
///   NOL utilization cap percentage, statutory tax rate, optional opening
///   carryforward balances, and optional node prefix.
///
/// # Errors
/// Returns an invalid-input error if `builder` has no periods, any required
/// input node ID or explicit prefix is empty, or any rate/cap falls outside
/// `[0.0, 1.0]`.
pub fn add_leveraged_tax_schedule(
    builder: &mut ModelBuilder,
    spec: &LeveragedTaxSpec,
) -> Result<LeveragedTaxNodes> {
    let first_period_id = builder
        .periods_slice()
        .first()
        .ok_or_else(|| {
            Error::invalid_input(
                "Leveraged tax template requires periods to be configured on the ModelBuilder first",
            )
        })?
        .get_id();

    for (field, id) in [
        ("ebit_node", spec.ebit_node.as_str()),
        ("interest_expense_node", spec.interest_expense_node.as_str()),
        ("ati_node", spec.ati_node.as_str()),
    ] {
        if id.trim().is_empty() {
            return Err(Error::invalid_input(format!(
                "Leveraged tax {field} must not be empty"
            )));
        }
    }
    if let Some(p) = spec.prefix.as_deref()
        && p.trim().is_empty()
    {
        return Err(Error::invalid_input(
            "Leveraged tax prefix, when supplied, must not be empty",
        ));
    }
    validate_unit_fraction("interest_limit_fraction", spec.interest_limit_fraction)?;
    validate_unit_fraction(
        "nol_utilization_cap_fraction",
        spec.nol_utilization_cap_fraction,
    )?;
    validate_unit_fraction("statutory_tax_rate", spec.statutory_tax_rate)?;

    let pfx = spec.prefix.as_deref();
    let nodes = LeveragedTaxNodes {
        interest_deduction_cap: qualify(pfx, "interest_deduction_cap"),
        disallowed_interest_beg: qualify(pfx, "disallowed_interest_beg"),
        disallowed_interest_added: qualify(pfx, "disallowed_interest_added"),
        disallowed_interest_utilized: qualify(pfx, "disallowed_interest_utilized"),
        disallowed_interest_end: qualify(pfx, "disallowed_interest_end"),
        deductible_interest: qualify(pfx, "deductible_interest"),
        ebt_before_nol: qualify(pfx, "ebt_before_nol"),
        nol_beg: qualify(pfx, "nol_beg"),
        nol_generated: qualify(pfx, "nol_generated"),
        nol_utilized: qualify(pfx, "nol_utilized"),
        nol_end: qualify(pfx, "nol_end"),
        taxable_income: qualify(pfx, "taxable_income"),
        cash_taxes: qualify(pfx, "cash_taxes"),
    };

    let limit_lit = fmt_f64(spec.interest_limit_fraction);
    let nol_cap_lit = fmt_f64(spec.nol_utilization_cap_fraction);
    let rate_lit = fmt_f64(spec.statutory_tax_rate);

    let interest_cap_formula = format!(
        "max({}, {} * 0.0) * {}",
        spec.ati_node, spec.ati_node, limit_lit
    );
    let disallowed_beg_formula = if let Some(opening) = spec.opening_disallowed_interest {
        let opening_id = format!("{}_opening", nodes.disallowed_interest_beg);
        builder.value(opening_id.as_str(), &[(first_period_id, opening)]);
        format!(
            "coalesce(lag({}, 1), {})",
            nodes.disallowed_interest_end, opening_id
        )
    } else {
        format!(
            "coalesce(lag({}, 1), {} * 0.0)",
            nodes.disallowed_interest_end, spec.interest_expense_node
        )
    };
    let disallowed_added_formula = format!(
        "max({} - {}, {} * 0.0)",
        spec.interest_expense_node, nodes.interest_deduction_cap, spec.interest_expense_node
    );
    let disallowed_utilized_formula = format!(
        "min({}, max({} - {}, {} * 0.0))",
        nodes.disallowed_interest_beg,
        nodes.interest_deduction_cap,
        spec.interest_expense_node,
        spec.interest_expense_node
    );
    let disallowed_end_formula = format!(
        "{} + {} - {}",
        nodes.disallowed_interest_beg,
        nodes.disallowed_interest_added,
        nodes.disallowed_interest_utilized
    );
    let deductible_interest_formula = format!(
        "{} - {} + {}",
        spec.interest_expense_node,
        nodes.disallowed_interest_added,
        nodes.disallowed_interest_utilized
    );
    let ebt_before_nol_formula = format!("{} - {}", spec.ebit_node, nodes.deductible_interest);

    let nol_beg_formula = if let Some(opening) = spec.opening_nol {
        let opening_id = format!("{}_opening", nodes.nol_beg);
        builder.value(opening_id.as_str(), &[(first_period_id, opening)]);
        format!("coalesce(lag({}, 1), {})", nodes.nol_end, opening_id)
    } else {
        format!(
            "coalesce(lag({}, 1), {} * 0.0)",
            nodes.nol_end, spec.ebit_node
        )
    };
    let nol_generated_formula = format!(
        "max({} * -1.0, {} * 0.0)",
        nodes.ebt_before_nol, nodes.ebt_before_nol
    );
    let nol_utilized_formula = format!(
        "min({}, max({}, {} * 0.0) * {})",
        nodes.nol_beg, nodes.ebt_before_nol, nodes.ebt_before_nol, nol_cap_lit
    );
    let nol_end_formula = format!(
        "{} + {} - {}",
        nodes.nol_beg, nodes.nol_generated, nodes.nol_utilized
    );
    let taxable_income_formula = format!(
        "max({}, {} * 0.0) - {}",
        nodes.ebt_before_nol, nodes.ebt_before_nol, nodes.nol_utilized
    );
    let cash_taxes_formula = format!("{} * {}", nodes.taxable_income, rate_lit);

    let specs = [
        (
            nodes.interest_deduction_cap.as_str(),
            "Interest Deduction Cap (163(j))",
            interest_cap_formula,
            RollupMethod::Sum,
        ),
        (
            nodes.disallowed_interest_beg.as_str(),
            "Disallowed Interest Carryforward (Beginning)",
            disallowed_beg_formula,
            RollupMethod::PeriodEnd,
        ),
        (
            nodes.disallowed_interest_added.as_str(),
            "Disallowed Interest Added",
            disallowed_added_formula,
            RollupMethod::Sum,
        ),
        (
            nodes.disallowed_interest_utilized.as_str(),
            "Disallowed Interest Utilized",
            disallowed_utilized_formula,
            RollupMethod::Sum,
        ),
        (
            nodes.disallowed_interest_end.as_str(),
            "Disallowed Interest Carryforward (Ending)",
            disallowed_end_formula,
            RollupMethod::PeriodEnd,
        ),
        (
            nodes.deductible_interest.as_str(),
            "Tax-Deductible Interest",
            deductible_interest_formula,
            RollupMethod::Sum,
        ),
        (
            nodes.ebt_before_nol.as_str(),
            "Pre-NOL Taxable Income",
            ebt_before_nol_formula,
            RollupMethod::Sum,
        ),
        (
            nodes.nol_beg.as_str(),
            "NOL Carryforward (Beginning)",
            nol_beg_formula,
            RollupMethod::PeriodEnd,
        ),
        (
            nodes.nol_generated.as_str(),
            "NOL Generated",
            nol_generated_formula,
            RollupMethod::Sum,
        ),
        (
            nodes.nol_utilized.as_str(),
            "NOL Utilized",
            nol_utilized_formula,
            RollupMethod::Sum,
        ),
        (
            nodes.nol_end.as_str(),
            "NOL Carryforward (Ending)",
            nol_end_formula,
            RollupMethod::PeriodEnd,
        ),
        (
            nodes.taxable_income.as_str(),
            "Taxable Income",
            taxable_income_formula,
            RollupMethod::Sum,
        ),
        (
            nodes.cash_taxes.as_str(),
            "Cash Income Taxes",
            cash_taxes_formula,
            RollupMethod::Sum,
        ),
    ];

    for (id, name, formula, rollup) in specs {
        builder.insert_node(
            NodeSpec::new(id, NodeType::Calculated)
                .with_name(name)
                .with_formula(formula)
                .with_rollup(rollup),
        );
    }

    Ok(nodes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extensions::{
        AccountType, ArticulationCheck, CorkscrewAccount, CorkscrewConfig, CorkscrewExtension,
    };
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::PeriodId;
    use finstack_quant_core::money::Money;
    use finstack_quant_statements::evaluator::Evaluator;

    #[test]
    fn fractional_tax_limits_round_trip_without_rescaling_or_silent_defaults() {
        let spec = LeveragedTaxSpec::standard(0.21);
        let wire = serde_json::to_value(&spec).unwrap();
        assert_eq!(wire["interest_limit_fraction"], 0.30);
        assert_eq!(wire["nol_utilization_cap_fraction"], 0.80);
        assert_eq!(
            serde_json::from_value::<LeveragedTaxSpec>(wire.clone()).unwrap(),
            spec
        );
        for old in ["interest_limit_pct", "nol_utilization_cap_pct"] {
            let mut stale = wire.clone();
            stale[old] = 0.05.into();
            assert!(serde_json::from_value::<LeveragedTaxSpec>(stale).is_err());
        }
    }

    #[test]
    fn leveraged_tax_schedule_enforces_163j_and_nol_corkscrews_on_monetary_model() {
        let y1 = PeriodId::annual(2025).unwrap();
        let y2 = PeriodId::annual(2026).unwrap();
        let y3 = PeriodId::annual(2027).unwrap();
        let usd = |v: f64| Money::new(v, Currency::USD).unwrap();
        let mut builder = ModelBuilder::new("leveraged-tax-usd");
        builder.periods("2025..2027", None).unwrap();
        // Y1: distressed — EBITDA=100, EBIT=10, Interest=50
        //     cap = 30 -> disallowed_added = 20, deductible = 30
        //     ebt_before_nol = 10 - 30 = -20 -> nol_generated = 20, nol_end = 20, cash_taxes = 0.
        // Y2: recovery — EBITDA=200, EBIT=120, Interest=40
        //     cap = 60 -> headroom = 20 -> disallowed_utilized = 20 -> disallowed_end = 0
        //     deductible = 40 + 20 = 60 -> ebt_before_nol = 120 - 60 = 60
        //     nol_beg = 20, 80% cap = 48 -> nol_utilized = 20 -> nol_end = 0
        //     taxable_income = 60 - 20 = 40 -> cash_taxes = 40 * 0.25 = 10.
        // Y3: high profitability with opening NOL check — EBITDA=200, EBIT=100, Interest=20
        //     cap = 60, disallowed_beg = 0 -> deductible = 20 -> ebt = 80
        //     nol_beg = 0 -> taxable_income = 80 -> cash_taxes = 20.
        builder.value_money(
            "ebitda",
            &[(y1, usd(100.0)), (y2, usd(200.0)), (y3, usd(200.0))],
        );
        builder.value_money(
            "ebit",
            &[(y1, usd(10.0)), (y2, usd(120.0)), (y3, usd(100.0))],
        );
        builder.value_money(
            "interest_expense",
            &[(y1, usd(50.0)), (y2, usd(40.0)), (y3, usd(20.0))],
        );

        let spec = LeveragedTaxSpec::standard(0.25);
        let nodes = add_leveraged_tax_schedule(&mut builder, &spec).unwrap();
        let model = builder.build().unwrap();
        let results = Evaluator::new().evaluate(&model).unwrap();

        let amt = |id: &str, p: &PeriodId| results.get_money(id, p).unwrap().amount();
        assert!((amt(&nodes.deductible_interest, &y1) - 30.0).abs() < 1e-9);
        assert!((amt(&nodes.disallowed_interest_end, &y1) - 20.0).abs() < 1e-9);
        assert!((amt(&nodes.nol_end, &y1) - 20.0).abs() < 1e-9);
        assert!((amt(&nodes.cash_taxes, &y1) - 0.0).abs() < 1e-9);

        assert!((amt(&nodes.disallowed_interest_utilized, &y2) - 20.0).abs() < 1e-9);
        assert!((amt(&nodes.disallowed_interest_end, &y2) - 0.0).abs() < 1e-9);
        assert!((amt(&nodes.deductible_interest, &y2) - 60.0).abs() < 1e-9);
        assert!((amt(&nodes.nol_utilized, &y2) - 20.0).abs() < 1e-9);
        assert!((amt(&nodes.nol_end, &y2) - 0.0).abs() < 1e-9);
        assert!((amt(&nodes.taxable_income, &y2) - 40.0).abs() < 1e-9);
        assert!((amt(&nodes.cash_taxes, &y2) - 10.0).abs() < 1e-9);

        assert!((amt(&nodes.cash_taxes, &y3) - 20.0).abs() < 1e-9);

        // Verify both carryforwards articulate cleanly under CorkscrewExtension
        // (off-balance-sheet tax attributes, so we check per-account roll-forward
        // validations rather than full A = L + E balance-sheet articulation).
        let corkscrew = CorkscrewExtension::new(CorkscrewConfig {
            accounts: vec![
                CorkscrewAccount {
                    node_id: nodes.disallowed_interest_end,
                    account_type: AccountType::Asset,
                    changes: vec![nodes.disallowed_interest_added],
                    decreases: vec![nodes.disallowed_interest_utilized],
                    beginning_balance_node: Some(nodes.disallowed_interest_beg),
                },
                CorkscrewAccount {
                    node_id: nodes.nol_end,
                    account_type: AccountType::Asset,
                    changes: vec![nodes.nol_generated],
                    decreases: vec![nodes.nol_utilized],
                    beginning_balance_node: Some(nodes.nol_beg),
                },
            ],
            tolerance: 1e-6,
            fail_on_error: false,
            articulation: ArticulationCheck::Auto,
        });
        let report = corkscrew.execute(&model, &results).unwrap();
        let validations = report.data["validations"].as_array().unwrap();
        assert_eq!(validations.len(), 2);
        for val in validations {
            assert_eq!(val["is_valid"].as_bool(), Some(true), "validation: {val}");
            assert!(
                val["max_error"].as_f64().unwrap() <= 1e-9,
                "validation: {val}"
            );
            // Three annual periods, each with a beginning-balance value
            // (2025 opens at the opening balance), so all three are validated.
            assert_eq!(val["periods_validated"].as_u64(), Some(3));
        }
    }

    #[test]
    fn scalar_tax_schedule_honors_opening_nol_and_80pct_cap() {
        let y1 = PeriodId::annual(2025).unwrap();
        let mut builder = ModelBuilder::new("leveraged-tax-scalar");
        builder.periods("2025..2025", None).unwrap();
        builder.value_scalar("ebitda", &[(y1, 100.0)]);
        builder.value_scalar("ebit", &[(y1, 100.0)]);
        builder.value_scalar("interest_expense", &[(y1, 0.0)]);

        let spec = LeveragedTaxSpec {
            opening_nol: Some(AmountOrScalar::scalar(200.0)),
            prefix: Some("us".into()),
            ..LeveragedTaxSpec::standard(0.21)
        };
        let nodes = add_leveraged_tax_schedule(&mut builder, &spec).unwrap();
        let results = Evaluator::new()
            .evaluate(&builder.build().unwrap())
            .unwrap();
        // 80% utilization cap on EBT=100 -> utilizes 80, leaves 120 NOL, taxable_income=20 -> taxes=4.20.
        assert!((results.get(&nodes.nol_utilized, &y1).unwrap() - 80.0).abs() < 1e-9);
        assert!((results.get(&nodes.nol_end, &y1).unwrap() - 120.0).abs() < 1e-9);
        assert!((results.get(&nodes.taxable_income, &y1).unwrap() - 20.0).abs() < 1e-9);
        assert!((results.get(&nodes.cash_taxes, &y1).unwrap() - 4.2).abs() < 1e-9);
    }
}
