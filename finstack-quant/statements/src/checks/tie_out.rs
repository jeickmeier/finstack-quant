//! Tie-outs of a model imported through a source mapping.
//!
//! A mapping can be wrong in ways no single cell shows: a missed sign flip,
//! a wrong scale, a digit a parser misread. Each shows up as a reported
//! figure that no longer agrees with the figures around it.
//! [`taxonomy_checks`] turns what the import and the taxonomy recorded on
//! the model's nodes into formula checks that compare them.

use super::suite::{CheckSuiteSpec, FormulaCheckMode, FormulaCheckSpec};
use super::types::{CheckCategory, CheckConfig, PeriodScope, Severity};
use crate::error::{Error, Result};
use crate::types::{FinancialModelSpec, NodeType, RollupMethod};

/// A signed sum of node ids as a formula: `a + b - c`.
fn signed_sum(terms: &[(bool, String)]) -> String {
    let mut formula = String::new();
    for (index, (negative, id)) in terms.iter().enumerate() {
        formula.push_str(match (index, negative) {
            (0, false) => "",
            (0, true) => "-",
            (_, false) => " + ",
            (_, true) => " - ",
        });
        formula.push_str(id);
    }
    formula
}

/// The `{ "node", "sign" }` entries of a recorded list, as signed terms.
fn terms(list: Option<&serde_json::Value>) -> Vec<(bool, String)> {
    list.and_then(|list| list.as_array())
        .map(|list| {
            list.iter()
                .filter_map(|entry| {
                    let negative = entry.get("sign")?.as_i64()? < 0;
                    Some((negative, entry.get("node")?.as_str()?.to_string()))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// What `import_mapped` recorded about a source row.
struct SourceRow<'a> {
    record: &'a serde_json::Value,
}

impl SourceRow<'_> {
    fn text(&self, key: &str) -> &str {
        self.record
            .get(key)
            .and_then(|value| value.as_str())
            .unwrap_or_default()
    }

    /// The row as a finding names it: label, section and position.
    fn place(&self) -> String {
        format!(
            "'{}' (section '{}', row {})",
            self.text("label"),
            self.text("section"),
            self.record
                .get("row")
                .and_then(|row| row.as_u64())
                .unwrap_or_default()
        )
    }

    fn tolerance(&self) -> f64 {
        self.record
            .get("tolerance")
            .and_then(|tolerance| tolerance.as_f64())
            .unwrap_or_default()
    }

    fn exemption(&self) -> Option<&str> {
        self.record
            .get("no_tie_out")
            .and_then(|reason| reason.as_str())
    }
}

struct Builder<'a> {
    model: &'a FinancialModelSpec,
    checks: Vec<FormulaCheckSpec>,
    exemptions: Vec<String>,
    /// Cumulative figures with no comparison: a row of plain numbers, or a
    /// total one of whose children has no such column.
    not_compared: Vec<String>,
}

impl<'a> Builder<'a> {
    fn source_row(&self, id: &str) -> Option<SourceRow<'a>> {
        Some(SourceRow {
            record: self.model.nodes.get(id)?.meta.get("source")?,
        })
    }

    /// Add one residual check: `reported - expected`, in the periods that
    /// have a reported figure.
    fn push(&mut self, check: TieOut<'_>) -> Result<()> {
        let holds_a_figure = |id: &String| {
            self.model.nodes.get(id.as_str()).is_some_and(|node| {
                node.node_type != NodeType::Value
                    || node
                        .values
                        .as_ref()
                        .is_some_and(|values| !values.is_empty())
            })
        };
        // A row with no figure in this column has nothing to tie out.
        if !check.reported.iter().any(|(_, id)| holds_a_figure(id)) {
            return Ok(());
        }
        let reported = signed_sum(&check.reported);
        for id in check.reads {
            if !self.model.nodes.contains_key(id.as_str()) {
                return Err(Error::invalid_input(format!(
                    "Tie-out '{}' reads '{id}', which the model no longer defines",
                    check.id
                )));
            }
        }
        self.checks.push(FormulaCheckSpec {
            id: check.id,
            name: check.name,
            category: check.category,
            severity: check.severity,
            mode: FormulaCheckMode::Residual,
            scope: check.scope,
            formula: format!("({reported}) - ({})", check.expected),
            eligibility: Some(format!("not is_missing({reported})")),
            message_template: check.message,
            tolerance: (check.tolerance > 0.0).then_some(check.tolerance),
        });
        Ok(())
    }

    /// A reported item against its derivation, for every mapped item that
    /// is also derivable.
    fn derived(&mut self) -> Result<()> {
        for (id, node) in &self.model.nodes {
            let Some(record) = node.meta.get("taxonomy") else {
                continue;
            };
            let rows = terms(record.get("rows"));
            let Some(derivation) = record.get("derivation").and_then(|d| d.as_str()) else {
                continue;
            };
            if rows.is_empty() {
                continue;
            }
            let sources: Vec<SourceRow<'_>> = rows
                .iter()
                .filter_map(|(_, row)| self.source_row(row))
                .collect();
            if let Some(exempt) = sources.iter().find(|row| row.exemption().is_some()) {
                self.exemptions.push(format!(
                    "{id} against `{derivation}`: row {} ({})",
                    exempt.place(),
                    exempt.exemption().unwrap_or_default()
                ));
                continue;
            }
            let places: Vec<String> = sources.iter().map(SourceRow::place).collect();
            let name = node.name.as_deref().unwrap_or(id.as_str());
            let mut reads: Vec<String> = rows.iter().map(|(_, row)| row.clone()).collect();
            reads.extend(crate::utils::formula::extract_all_identifiers(derivation)?);
            self.push(TieOut {
                id: format!("tie_out.derived.{id}"),
                name: format!("Reported {name} equals {derivation}"),
                category: CheckCategory::InternalConsistency,
                reported: rows.clone(),
                expected: derivation.to_string(),
                message: format!(
                    "{{period}}: reported '{id}' from row {} differs from `{derivation}`; check \
                     the sign and scale of the rows behind both",
                    places.join(", ")
                ),
                tolerance: sources.iter().map(SourceRow::tolerance).fold(0.0, f64::max),
                // A derivation is the standard definition, not an identity
                // every filer's subtotal meets (other income, FX on cash):
                // a difference is listed and does not fail the suite.
                severity: Severity::Warning,
                scope: PeriodScope::AllPeriods,
                reads: &reads,
            })?;
        }
        Ok(())
    }

    /// Each total row against its children, and each cumulative column
    /// against the discrete series.
    fn rows(&mut self) -> Result<()> {
        for (id, node) in &self.model.nodes {
            let Some(row) = self.source_row(id.as_str()) else {
                continue;
            };
            if row.record.get("basis").is_some() {
                continue;
            }
            let children = terms(row.record.get("total_of"));
            let cumulative: Vec<(&str, String)> = ["ytd", "ltm"]
                .into_iter()
                .map(|suffix| (suffix, format!("{id}.{suffix}")))
                .filter(|(_, sibling)| self.model.nodes.contains_key(sibling.as_str()))
                .collect();
            if children.is_empty() && cumulative.is_empty() {
                continue;
            }
            let place = row.place();
            let tolerance = row.tolerance();

            if !children.is_empty() {
                let reads: Vec<String> = children.iter().map(|(_, child)| child.clone()).collect();
                self.push(TieOut {
                    id: format!("tie_out.total.{id}"),
                    name: format!("Total {place} equals its rows"),
                    category: CheckCategory::InternalConsistency,
                    reported: vec![(false, id.to_string())],
                    expected: signed_sum(&children),
                    message: format!(
                        "{{period}}: total row {place} differs from the sum of its {} rows; a \
                         cell of the total or of a child may be misread",
                        children.len()
                    ),
                    tolerance,
                    scope: PeriodScope::AllPeriods,
                    severity: Severity::Error,
                    reads: &reads,
                })?;
                // The same total in a cumulative column, when every child
                // has that column too.
                for (suffix, sibling) in &cumulative {
                    let siblings: Vec<(bool, String)> = children
                        .iter()
                        .map(|(negative, child)| (*negative, format!("{child}.{suffix}")))
                        .collect();
                    if siblings
                        .iter()
                        .any(|(_, child)| !self.model.nodes.contains_key(child.as_str()))
                    {
                        self.not_compared.push(format!(
                            "the {suffix} figure of total row {place}, a child of which has none"
                        ));
                        continue;
                    }
                    self.push(TieOut {
                        id: format!("tie_out.total.{sibling}"),
                        name: format!("Total {place} equals its rows ({suffix})"),
                        category: CheckCategory::InternalConsistency,
                        reported: vec![(false, sibling.clone())],
                        expected: signed_sum(&siblings),
                        message: format!(
                            "{{period}}: the {suffix} figure of total row {place} differs from \
                             the sum of its {} rows",
                            children.len()
                        ),
                        tolerance,
                        scope: PeriodScope::AllPeriods,
                        severity: Severity::Error,
                        reads: &[],
                    })?;
                }
            }

            // A row stated as a plain number, such as a margin, does not
            // add across periods.
            if row.text("unit") == "scalar" {
                if !cumulative.is_empty() {
                    self.not_compared
                        .push(format!("row {place}, a plain number"));
                }
                continue;
            }
            let stock = node.rollup == Some(RollupMethod::PeriodEnd);
            for (suffix, sibling) in &cumulative {
                let (expected, what) = match (stock, *suffix) {
                    (true, _) => (id.to_string(), "the period-end figure"),
                    (false, "ytd") => (format!("ytd({id})"), "the sum of the year's periods"),
                    (false, _) => (format!("ttm({id})"), "the sum of the last twelve months"),
                };
                self.push(TieOut {
                    id: format!("tie_out.{suffix}.{id}"),
                    name: format!("Reported {suffix} of {place} equals {what}"),
                    category: CheckCategory::InternalConsistency,
                    reported: vec![(false, sibling.clone())],
                    expected,
                    message: format!(
                        "{{period}}: the reported {suffix} figure of row {place} differs from \
                         {what}"
                    ),
                    tolerance,
                    scope: PeriodScope::AllPeriods,
                    severity: Severity::Error,
                    reads: &[],
                })?;
            }
        }
        Ok(())
    }

    /// The balance-sheet identity and the cash roll-forward, when the model
    /// has their items.
    fn identities(&mut self, tolerance: f64) -> Result<()> {
        let has = |ids: &[&str]| ids.iter().all(|id| self.model.nodes.contains_key(*id));
        if has(&["total_assets", "total_liabilities", "total_equity"]) {
            self.push(TieOut {
                id: "tie_out.balance_sheet".to_string(),
                name: "Assets equal liabilities plus equity".to_string(),
                category: CheckCategory::AccountingIdentity,
                reported: vec![(false, "total_assets".to_string())],
                expected: "total_liabilities + total_equity".to_string(),
                message: "{period}: total_assets differs from total_liabilities + total_equity"
                    .to_string(),
                tolerance,
                scope: PeriodScope::ActualsOnly,
                severity: Severity::Error,
                reads: &[],
            })?;
        }
        if has(&["cash", "net_change_in_cash"]) {
            self.push(TieOut {
                id: "tie_out.cash_roll_forward".to_string(),
                name: "Cash moves by the net change in cash".to_string(),
                category: CheckCategory::CrossStatementReconciliation,
                reported: vec![(false, "cash".to_string())],
                expected: "lag(cash, 1) + net_change_in_cash".to_string(),
                message: "{period}: cash differs from the prior period's cash plus \
                          net_change_in_cash"
                    .to_string(),
                tolerance,
                scope: PeriodScope::ActualsOnly,
                severity: Severity::Error,
                reads: &[],
            })?;
        }
        Ok(())
    }
}

/// One comparison of a reported figure with what it should equal.
struct TieOut<'a> {
    id: String,
    name: String,
    category: CheckCategory,
    reported: Vec<(bool, String)>,
    expected: String,
    message: String,
    tolerance: f64,
    severity: Severity,
    /// The identities read item nodes, which a forecast fills too; they
    /// are tie-outs of reported figures, so they run on actuals only.
    scope: PeriodScope,
    reads: &'a [String],
}

/// The tie-outs of a model imported through a source mapping, as a check
/// suite.
///
/// Every check is a residual formula check that compares a reported figure
/// with what it should equal, within the tolerance the mapping stated (one
/// reported unit by default). All are of error severity except the
/// derivation check, which is a warning:
///
/// - `tie_out.derived.<item>`: an item that is both reported and derivable,
///   against its derivation (reported gross profit against
///   `revenue - cogs`). A missed sign or a wrong scale is listed here, as
///   a warning that does not fail the suite: a derivation is the standard
///   definition, not an identity every filer's subtotal meets.
/// - `tie_out.total.<row node>`: a row the mapping marks `total_of`,
///   against the signed sum of its children; in a cumulative column every
///   child has, as `tie_out.total.<row node>.ytd` or `.ltm` (one a child
///   lacks is listed in the suite's
///   description). A misread digit fails here, and the finding names the
///   row, its section and position, and the period.
/// - `tie_out.ytd.<row node>` and `tie_out.ltm.<row node>`: a cumulative
///   column against the discrete series. A flow is compared with `ytd` or
///   `ttm` of the row, over the model's own reporting year; a balance with
///   the period-end figure. A row of plain numbers (`"unit": "scalar"`, a
///   margin or a headcount) is not compared, because a ratio does not add;
///   the suite's description lists those rows.
/// - `tie_out.balance_sheet` and `tie_out.cash_roll_forward`, when the
///   model has `total_assets`, `total_liabilities` and `total_equity`, or
///   `cash` and `net_change_in_cash`. These two read the items, which a
///   forecast fills too, and run on actual periods only.
///
/// A check runs in the periods that hold its reported figure, and a row
/// with no figure at all in a column has no check for it. Where the
/// other side has no value there (a child with no cell, a year with a
/// quarter missing, the first period of the roll-forward), the period is
/// incomplete: not checkable, and never a pass. An item mapped from a row
/// the mapping gives `no_tie_out` has no `tie_out.derived` check; the
/// suite's description lists each exemption with its reason.
///
/// # Arguments
///
/// * `model` - A built model. The checks are read from what
///   `import_mapped` and the taxonomy recorded in the nodes' `meta`
///   (`"source"` and `"taxonomy"`), so a model that was not imported
///   through a mapping gets the two identities at most.
///
/// # Errors
///
/// Returns an invalid-input error if a recorded row or child is no longer a
/// node of the model, and a formula-parse error if a recorded derivation is
/// not valid.
///
/// # Example
///
/// ```
/// # use finstack_quant_statements::builder::ModelBuilder;
/// # use finstack_quant_statements::checks::taxonomy_checks;
/// # use finstack_quant_statements::evaluator::ObservationCutoff;
/// # use finstack_quant_statements::source::{SourceMapping, SourceTable};
/// # use finstack_quant_statements::taxonomy::Taxonomy;
/// # fn main() -> finstack_quant_statements::Result<()> {
/// let source = SourceTable::from_rows(
///     "balance",
///     &["FY2024"],
///     &[
///         ("Cash", vec![Some(40.0)]),
///         ("Receivables", vec![Some(60.0)]),
///         // A parser read 100 as 180.
///         ("Total current assets", vec![Some(180.0)]),
///     ],
/// )?;
/// let mapping = SourceMapping::from_json_str(
///     r#"{ "taxonomy": "corporate",
///          "columns": [ { "header": "FY2024", "period": "2024" } ],
///          "rows": [
///            { "source": "Cash", "section": "balance", "to": "cash" },
///            { "source": "Receivables", "section": "balance", "to": "accounts_receivable" },
///            { "source": "Total current assets", "section": "balance", "to": "current_assets",
///              "total_of": ["Cash", "Receivables"] } ] }"#,
/// )?;
/// let mut builder = ModelBuilder::new("borrower");
/// builder.periods("2024..2024", Some("2024"))?;
/// builder.taxonomy(Taxonomy::load("corporate")?)?;
/// builder.import_mapped(&source, &mapping)?;
/// let model = builder.build()?;
///
/// let suite = taxonomy_checks(&model)?.resolve()?;
/// let report = suite.run_model(&model, &ObservationCutoff::FullSnapshot, None)?;
/// let finding = &report.results[0].findings[0];
/// assert_eq!(report.results[0].check_id, "tie_out.total.src.balance.total_current_assets");
/// assert!(finding.message.contains("'Total current assets' (section 'balance', row 3)"));
/// # Ok(())
/// # }
/// ```
pub fn taxonomy_checks(model: &FinancialModelSpec) -> Result<CheckSuiteSpec> {
    let mut builder = Builder {
        model,
        checks: Vec::new(),
        exemptions: Vec::new(),
        not_compared: Vec::new(),
    };
    builder.derived()?;
    builder.rows()?;
    // The identities are over whole statements: allow the widest unit any
    // imported row was reported in.
    let widest = model
        .nodes
        .keys()
        .filter_map(|id| builder.source_row(id.as_str()))
        .map(|row| row.tolerance())
        .fold(0.0, f64::max);
    builder.identities(widest)?;

    let mut description = format!(
        "{} tie-outs of the figures imported into '{}'.",
        builder.checks.len(),
        model.id
    );
    if !builder.exemptions.is_empty() {
        description.push_str(" Left out by the mapping: ");
        description.push_str(&builder.exemptions.join("; "));
        description.push('.');
    }
    if !builder.not_compared.is_empty() {
        description.push_str(" Cumulative figures not compared: ");
        description.push_str(&builder.not_compared.join("; "));
        description.push('.');
    }
    Ok(CheckSuiteSpec {
        name: "taxonomy_tie_outs".to_string(),
        description: Some(description),
        builtin_checks: Vec::new(),
        formula_checks: builder.checks,
        config: CheckConfig::default(),
    })
}
