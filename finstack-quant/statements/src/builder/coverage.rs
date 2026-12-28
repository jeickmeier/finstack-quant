//! The coverage report of a model under construction.

use super::ModelBuilder;
use super::resolve::{
    TAXONOMY_META, collect_missing_leaves, missing_inputs, stage_available_metrics, stage_taxonomy,
};
use crate::coverage::{
    FindingCode, ItemCoverage, ItemStatus, MappingFinding, MappingReport, MetricCoverage,
    MetricStatus, MissingInput, SourceRowRef,
};
use crate::dsl::{StmtExpr, parse_formula};
use crate::error::Result;
use crate::registry::Registry;
use crate::taxonomy::{NormalSign, Taxonomy, fold_label};
use crate::types::{NodeId, NodeSpec};
use finstack_quant_core::dates::PeriodId;
use indexmap::{IndexMap, IndexSet};

type Nodes = IndexMap<NodeId, NodeSpec>;

/// The position of an imported source row, read from the `meta["source"]`
/// entry `import_mapped` writes. `None` for any other node and for the
/// cumulative siblings of a row.
fn source_row(node: &NodeSpec) -> Option<SourceRowRef> {
    let source = node.meta.get("source")?;
    if source.get("basis").is_some() {
        return None;
    }
    Some(SourceRowRef {
        node: node.node_id.to_string(),
        section: source.get("section")?.as_str()?.to_string(),
        label: source.get("label")?.as_str()?.to_string(),
        row: usize::try_from(source.get("row")?.as_u64()?).ok()?,
    })
}

/// How the taxonomy staged a node: its signed source terms and the
/// derivation it falls back to.
fn staged(node: &NodeSpec) -> (Vec<(f64, NodeId)>, Option<String>) {
    let Some(record) = node.meta.get(TAXONOMY_META) else {
        return (Vec::new(), None);
    };
    let rows = record
        .get("rows")
        .and_then(|rows| rows.as_array())
        .map(|rows| {
            rows.iter()
                .filter_map(|row| {
                    let sign = if row.get("sign")?.as_i64()? < 0 {
                        -1.0
                    } else {
                        1.0
                    };
                    Some((sign, NodeId::new(row.get("node")?.as_str()?)))
                })
                .collect()
        })
        .unwrap_or_default();
    let derivation = record
        .get("derivation")
        .and_then(|derivation| derivation.as_str())
        .map(str::to_string);
    (rows, derivation)
}

/// Whether a node holds no figure in any period, decided from the model's
/// definition alone.
///
/// A node with an observation or a forecast holds something. A formula holds
/// nothing when an operand it cannot do without holds nothing: either side
/// of an operator or of `ratio`, the series a function is applied to, and
/// every argument of `coalesce` or of an aggregate (`sum`, `mean`, `min`,
/// `max`), which may skip a missing one.
struct Emptiness<'a> {
    nodes: &'a Nodes,
    known: IndexMap<String, bool>,
}

impl Emptiness<'_> {
    fn node(&mut self, id: &str) -> bool {
        if let Some(known) = self.known.get(id) {
            return *known;
        }
        let Some(node) = self.nodes.get(id) else {
            return false;
        };
        if node
            .values
            .as_ref()
            .is_some_and(|values| !values.is_empty())
            || node.forecast.is_some()
        {
            self.known.insert(id.to_string(), false);
            return false;
        }
        // A node that reads itself through a lag is not empty for that reason.
        self.known.insert(id.to_string(), false);
        let empty = match node.formula_text.as_deref().map(parse_formula) {
            None => true,
            Some(Ok(expr)) => self.expr(&expr),
            Some(Err(_)) => false,
        };
        self.known.insert(id.to_string(), empty);
        empty
    }

    fn expr(&mut self, expr: &StmtExpr) -> bool {
        match expr {
            StmtExpr::Literal(_) | StmtExpr::CsRef { .. } => false,
            StmtExpr::NodeRef(id) => self.node(id.as_str()),
            StmtExpr::AsMoney { value, .. } => self.expr(value),
            StmtExpr::UnaryOp { operand, .. } => self.expr(operand),
            StmtExpr::BinOp { left, right, .. } => self.expr(left) || self.expr(right),
            StmtExpr::IfThenElse {
                condition,
                then_expr,
                else_expr,
            } => self.expr(condition) || (self.expr(then_expr) && self.expr(else_expr)),
            StmtExpr::Call { func, args } => match func.as_str() {
                "is_missing" => false,
                // An aggregate over several arguments may skip a missing one.
                "coalesce" | "sum" | "mean" | "min" | "max" => {
                    args.iter().all(|arg| self.expr(arg))
                }
                "ratio" => args.iter().any(|arg| self.expr(arg)),
                // The first argument is the series; the rest are parameters.
                _ => args.first().is_some_and(|arg| self.expr(arg)),
            },
        }
    }

    /// The empty inputs behind the empty node `id`: a mapped item or a node
    /// with no formula is named; any other node is followed into its formula.
    fn name(&mut self, id: &str, seen: &mut IndexSet<String>, out: &mut IndexSet<String>) {
        if !seen.insert(id.to_string()) {
            return;
        }
        let Some(node) = self.nodes.get(id) else {
            return;
        };
        let Some(formula) = node.formula_text.as_deref() else {
            out.insert(id.to_string());
            return;
        };
        if !staged(node).0.is_empty() {
            out.insert(id.to_string());
            return;
        }
        let before = out.len();
        for input in crate::utils::formula::extract_all_identifiers(formula).unwrap_or_default() {
            if self.node(&input) {
                self.name(&input, seen, out);
            }
        }
        if out.len() == before {
            out.insert(id.to_string());
        }
    }
}

/// The undefined identifiers `id` would resolve from: through a blocked
/// metric's formula or an item's derivation, down to identifiers with no
/// definition to fall back on.
fn needs(
    id: &str,
    nodes: &Nodes,
    blocked: &Nodes,
    taxonomy: Option<&Taxonomy>,
    seen: &mut IndexSet<String>,
    out: &mut IndexSet<String>,
) -> Result<()> {
    if !seen.insert(id.to_string()) {
        return Ok(());
    }
    if let Some(formula) = blocked
        .get(id)
        .and_then(|node| node.formula_text.as_deref())
    {
        for input in missing_inputs(formula, nodes)? {
            let derivable = taxonomy
                .and_then(|taxonomy| taxonomy.get_item(&input))
                .is_some_and(|item| item.derivation.is_some());
            if blocked.contains_key(input.as_str()) || derivable {
                needs(&input, nodes, blocked, taxonomy, seen, out)?;
            } else {
                out.insert(input);
            }
        }
    } else if let Some(taxonomy) = taxonomy
        && taxonomy
            .get_item(id)
            .is_some_and(|item| item.derivation.is_some())
    {
        let mut leaves = IndexSet::new();
        collect_missing_leaves(id, nodes, taxonomy, &mut leaves);
        out.extend(leaves.into_iter().map(str::to_string));
    }
    Ok(())
}

impl ModelBuilder {
    /// Report what the model covers, as it stands: where each taxonomy item
    /// gets its figures, and which metrics of `registry` can be computed.
    ///
    /// The report is resolved exactly as [`build`](Self::build) resolves the
    /// model, on a copy: mapped items, then derivations, then metrics. It
    /// can be asked for at any point and does not change the builder. It
    /// also answers when `build` would fail because a metric added by name
    /// is missing an input; that metric is listed as blocked.
    ///
    /// - An item is `reported`, `derived`, `defined` by the model, `no_data`
    ///   or `missing`, with the periods its derivation fills and, when
    ///   missing, the metrics it blocks.
    /// - A metric is `available`, `blocked` with every missing input, or
    ///   `no_data` when it resolves but an input holds no figure in any
    ///   period, such as a row reported only year to date. Availability is
    ///   about references, not values: a period with a missing input still
    ///   evaluates to no value. `no_data` is decided from definitions alone
    ///   and errs towards `available`.
    /// - A source row kept with no standard item is listed as unmapped.
    /// - Findings warn of an item with a positive normal sign that is
    ///   negative in every reported period, and of two rows of one section
    ///   with one label and the same figures.
    ///
    /// # Arguments
    ///
    /// * `registry` - Metrics to report on, one entry each in registry
    ///   order. They are resolved together with the metrics already offered
    ///   through
    ///   [`add_available_metrics`](Self::add_available_metrics); the
    ///   registry itself is not added to the builder.
    ///
    /// # Errors
    ///
    /// Returns a build error if an item is mapped from source rows and also
    /// defined by the model, and a formula-parse error if a derivation or
    /// metric formula is not valid.
    ///
    /// # Example
    ///
    /// ```
    /// # use finstack_quant_statements::builder::ModelBuilder;
    /// # use finstack_quant_statements::coverage::MetricStatus;
    /// # use finstack_quant_statements::registry::Registry;
    /// # use finstack_quant_statements::taxonomy::Taxonomy;
    /// # fn main() -> finstack_quant_statements::Result<()> {
    /// let mut model_builder = ModelBuilder::new("test");
    /// model_builder.periods("2025Q1..Q2", None)?;
    /// model_builder.taxonomy(Taxonomy::load("corporate")?)?;
    /// model_builder.value_scalar("revenue", &[]);
    /// let report = model_builder.coverage(&Registry::with_builtins()?)?;
    ///
    /// let margin = report.metrics.iter().find(|m| m.id == "fin.gross_margin");
    /// let margin = margin.expect("built-in metric");
    /// assert_eq!(margin.status, MetricStatus::Blocked);
    /// // `gross_profit` would resolve once the model defines `cogs`.
    /// assert_eq!(margin.missing[0].id, "gross_profit");
    /// assert_eq!(margin.missing[0].needs, ["cogs"]);
    /// # Ok(())
    /// # }
    /// ```
    pub fn coverage(&self, registry: &Registry) -> Result<MappingReport> {
        let taxonomy = self.taxonomy.as_ref();
        let mut nodes = self.nodes.clone();
        let mut offered = self.available_metrics.clone();
        offered.extend(
            registry
                .all_metrics()
                .map(|(id, metric)| (NodeId::new(id), Self::metric_node(id, metric))),
        );
        // A metric added by name that cannot resolve is a node already. It
        // is blocked, and so is whatever reads it.
        for metric_id in &self.requested_metrics {
            let unresolved = match nodes.get(metric_id).and_then(|n| n.formula_text.as_deref()) {
                Some(formula) => !missing_inputs(formula, &nodes)?.is_empty(),
                None => false,
            };
            if unresolved && let Some(node) = nodes.shift_remove(metric_id) {
                offered.insert(metric_id.clone(), node);
            }
        }
        stage_taxonomy(&mut nodes, &self.mapped_items, taxonomy)?;
        let blocked = stage_available_metrics(&mut nodes, offered)?;

        let mut emptiness = Emptiness {
            nodes: &nodes,
            known: IndexMap::new(),
        };
        let mut metrics = Vec::new();
        for (id, metric) in registry.all_metrics() {
            let mut coverage = MetricCoverage {
                id: id.to_string(),
                name: metric.definition.name.clone(),
                status: MetricStatus::Available,
                missing: Vec::new(),
                no_data: Vec::new(),
            };
            if let Some(node) = blocked.get(id) {
                coverage.status = MetricStatus::Blocked;
                let formula = node.formula_text.as_deref().unwrap_or_default();
                for input in missing_inputs(formula, &nodes)? {
                    let mut seen = IndexSet::from([id.to_string()]);
                    let mut out = IndexSet::new();
                    needs(&input, &nodes, &blocked, taxonomy, &mut seen, &mut out)?;
                    coverage.missing.push(MissingInput {
                        id: input,
                        needs: out.into_iter().collect(),
                    });
                }
            } else if emptiness.node(id) {
                coverage.status = MetricStatus::NoData;
                let mut out = IndexSet::new();
                emptiness.name(id, &mut IndexSet::new(), &mut out);
                coverage.no_data = out.into_iter().collect();
            }
            metrics.push(coverage);
        }

        let mut items = Vec::new();
        let mut findings = Vec::new();
        let mut mapped_rows: IndexSet<NodeId> = IndexSet::new();
        for item in taxonomy
            .map(|taxonomy| taxonomy.items.as_slice())
            .unwrap_or_default()
        {
            let mut coverage = ItemCoverage {
                id: item.id.clone(),
                name: item.name.clone(),
                status: ItemStatus::Missing,
                rows: Vec::new(),
                reported_periods: Vec::new(),
                derivation: None,
                derived_periods: Vec::new(),
                cumulative: Vec::new(),
                needs: Vec::new(),
                blocks: Vec::new(),
            };
            let Some(node) = nodes.get(item.id.as_str()) else {
                if item.derivation.is_some()
                    && let Some(taxonomy) = taxonomy
                {
                    let mut leaves = IndexSet::new();
                    collect_missing_leaves(&item.id, &nodes, taxonomy, &mut leaves);
                    coverage.needs = leaves.into_iter().map(str::to_string).collect();
                }
                coverage.blocks = metrics
                    .iter()
                    .filter(|metric| {
                        metric
                            .missing
                            .iter()
                            .any(|input| input.id == item.id || input.needs.contains(&item.id))
                    })
                    .map(|metric| metric.id.clone())
                    .collect();
                items.push(coverage);
                continue;
            };
            let (terms, derivation) = staged(node);
            mapped_rows.extend(terms.iter().map(|(_, node_id)| node_id.clone()));
            let term_nodes: Vec<(f64, &NodeSpec)> = terms
                .iter()
                .filter_map(|(sign, node_id)| Some((*sign, nodes.get(node_id)?)))
                .collect();
            coverage.rows = term_nodes
                .iter()
                .filter_map(|(_, row)| source_row(row))
                .collect();
            for (_, row) in &term_nodes {
                for suffix in ["ytd", "ltm"] {
                    let sibling = format!("{}.{suffix}", row.node_id);
                    if nodes.contains_key(sibling.as_str()) {
                        coverage.cumulative.push(sibling);
                    }
                }
            }

            // The reported sum has a figure where every row has one.
            let reported_sum = |period: &PeriodId| -> Option<f64> {
                if term_nodes.is_empty() {
                    return None;
                }
                term_nodes.iter().try_fold(0.0, |sum, (sign, row)| {
                    Some(sum + sign * row.values.as_ref()?.get(period)?.value())
                })
            };
            let mut sums = Vec::new();
            for period in self.periods_slice() {
                if let Some(sum) = reported_sum(&period.get_id()) {
                    coverage.reported_periods.push(period.get_id());
                    sums.push(sum);
                } else if derivation.is_some()
                    && (period.is_actual() || node.forecast.is_none())
                    && !node
                        .values
                        .as_ref()
                        .is_some_and(|values| values.contains_key(&period.get_id()))
                {
                    coverage.derived_periods.push(period.get_id());
                }
            }
            coverage.status = if emptiness.node(&item.id) {
                ItemStatus::NoData
            } else if !coverage.reported_periods.is_empty() {
                ItemStatus::Reported
            } else if derivation.is_some() {
                ItemStatus::Derived
            } else if !term_nodes.is_empty() {
                ItemStatus::Reported
            } else {
                ItemStatus::Defined
            };
            if coverage.status == ItemStatus::NoData {
                coverage.derived_periods.clear();
            }
            coverage.derivation = derivation;

            if item.normal_sign == NormalSign::Positive
                && !sums.is_empty()
                && sums.iter().all(|sum| *sum < 0.0)
            {
                findings.push(MappingFinding {
                    code: FindingCode::NegativeItem,
                    message: format!(
                        "'{}' is negative in every period it is reported; its normal sign is \
                         positive, so a mapping row may need \"sign\": -1",
                        item.id
                    ),
                    item: Some(item.id.clone()),
                    rows: coverage.rows.clone(),
                });
            }

            // Two rows of one item with the same figures are one figure
            // reported twice, such as net income on the income statement and
            // again on the cash flow statement.
            let twice = term_nodes
                .iter()
                .enumerate()
                .find_map(|(index, (sign, row))| {
                    let values = row
                        .values
                        .as_ref()
                        .filter(|values| values.values().any(|value| value.value() != 0.0))?;
                    let (_, first) = term_nodes[..index].iter().find(|(other_sign, other)| {
                        (*other_sign < 0.0) == (*sign < 0.0)
                            && other.values.as_ref() == Some(values)
                    })?;
                    Some((source_row(first)?, source_row(row)?))
                });
            let repeated = twice.is_some();
            if let Some((first, second)) = twice {
                findings.push(MappingFinding {
                    code: FindingCode::DoubleCounted,
                    message: format!(
                        "rows '{}' (section '{}') and '{}' (section '{}') both map to '{}' and \
                         hold the same figures in every period, so the item counts them twice; \
                         ignore one",
                        first.label, first.section, second.label, second.section, item.id
                    ),
                    item: Some(item.id.clone()),
                    rows: vec![first, second],
                });
            }
            // One row that equals the signed sum of the item's other rows in
            // every period the item is reported is a total mapped alongside
            // its lines. `sums` holds the item's figure in each such period.
            let total = term_nodes
                .iter()
                .filter(|_| !repeated && term_nodes.len() > 2)
                .find(|(sign, row)| {
                    let tolerance = row
                        .meta
                        .get("source")
                        .and_then(|source| source.get("tolerance")?.as_f64())
                        .unwrap_or(0.0);
                    let figures: Vec<f64> = coverage
                        .reported_periods
                        .iter()
                        .filter_map(|period| Some(sign * row.values.as_ref()?.get(period)?.value()))
                        .collect();
                    figures.iter().any(|figure| *figure != 0.0)
                        && figures
                            .iter()
                            .zip(&sums)
                            .all(|(figure, sum)| (2.0 * figure - sum).abs() <= tolerance)
                })
                .and_then(|(_, row)| source_row(row));
            if let Some(total) = total {
                findings.push(MappingFinding {
                    code: FindingCode::DoubleCounted,
                    message: format!(
                        "row '{}' (section '{}') equals the sum of the other rows mapped to \
                         '{}' in every period, so the item counts those rows twice; ignore the \
                         total or its lines",
                        total.label, total.section, item.id
                    ),
                    item: Some(item.id.clone()),
                    rows: coverage.rows.clone(),
                });
            }
            items.push(coverage);
        }

        let source_rows: Vec<(SourceRowRef, &NodeSpec)> = nodes
            .values()
            .filter_map(|node| Some((source_row(node)?, node)))
            .collect();
        // Within one section only: a figure such as net income is properly
        // on two statements.
        let mut first_with: IndexMap<(&str, String), Vec<&(SourceRowRef, &NodeSpec)>> =
            IndexMap::new();
        for entry in &source_rows {
            let (row, node) = entry;
            let Some(values) = node
                .values
                .as_ref()
                .filter(|values| values.values().any(|value| value.value() != 0.0))
            else {
                continue;
            };
            let earlier = first_with
                .entry((row.section.as_str(), fold_label(&row.label)))
                .or_default();
            if let Some((first, _)) = earlier
                .iter()
                .find(|(_, other)| other.values.as_ref() == Some(values))
            {
                findings.push(MappingFinding {
                    code: FindingCode::RepeatedRow,
                    message: format!(
                        "rows '{}' (section '{}', row {}) and '{}' (section '{}', row {}) hold \
                         the same figures in every period; one may be a repeat",
                        first.label, first.section, first.row, row.label, row.section, row.row
                    ),
                    item: None,
                    rows: vec![first.clone(), row.clone()],
                });
            } else {
                earlier.push(entry);
            }
        }

        Ok(MappingReport {
            taxonomy: taxonomy.map(|taxonomy| taxonomy.id.clone()),
            items,
            metrics,
            unmapped: source_rows
                .into_iter()
                .filter(|(_, node)| !mapped_rows.contains(&node.node_id))
                .map(|(row, _)| row)
                .collect(),
            findings,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evaluator::Evaluator;

    /// The no-data rule against the evaluator: wherever it says a formula
    /// over an empty node holds nothing, no period evaluates to a value.
    #[test]
    fn a_formula_called_empty_evaluates_to_nothing() {
        let q1 = PeriodId::quarter(2025, 1).expect("quarter");
        let q2 = PeriodId::quarter(2025, 2).expect("quarter");
        let empty = [
            "x + y",
            "y - x",
            "x * 2",
            "y / x",
            "-x",
            "x > 0",
            "x > 0 and y > 0",
            "if(x > 0, y, 1)",
            "if(y > 0, x, x)",
            "ratio(y, x)",
            "ratio(x, y)",
            "abs(x)",
            "sqrt(x)",
            "round(x, 2)",
            "pow(x, 2)",
            "clamp(x, 0, 1)",
            "lag(x, 1)",
            "diff(x, 1)",
            "pct_change(x, 1)",
            "growth_rate(x, 1)",
            "ttm(x)",
            "ytd(x)",
            "cumsum(x)",
            "rolling_sum(x, 2)",
            "rolling_mean(x, 2)",
            "ewm_mean(x, 0.5)",
            "annualize(x, 4)",
            "coalesce(x, x)",
            "sum(x, x)",
            "x_alias + 1",
        ];
        let filled = [
            "coalesce(x, y)",
            "sum(x, y)",
            "is_missing(x)",
            "if(y > 0, y, x)",
            "y + 1",
        ];
        let mut builder = ModelBuilder::new("probe");
        builder.periods("2025Q1..Q2", None).expect("periods");
        builder.value_scalar("x", &[]);
        builder.value_scalar("y", &[(q1, 1.0), (q2, 2.0)]);
        builder.compute("x_alias", "x").expect("formula");
        let all: Vec<&str> = empty.iter().chain(&filled).copied().collect();
        for (index, formula) in all.iter().enumerate() {
            builder
                .compute(format!("f{index}"), *formula)
                .unwrap_or_else(|error| panic!("{formula}: {error}"));
        }
        let mut emptiness = Emptiness {
            nodes: &builder.nodes,
            known: IndexMap::new(),
        };
        let verdicts: Vec<bool> = (0..all.len())
            .map(|index| emptiness.node(&format!("f{index}")))
            .collect();
        let model = builder.clone().build().expect("model");
        let result = Evaluator::new().evaluate(&model).expect("evaluation");
        for (index, formula) in all.iter().enumerate() {
            assert_eq!(verdicts[index], index < empty.len(), "{formula}");
            if verdicts[index] {
                for period in [q1, q2] {
                    assert_eq!(result.get(&format!("f{index}"), &period), None, "{formula}");
                }
            }
        }
    }
}
