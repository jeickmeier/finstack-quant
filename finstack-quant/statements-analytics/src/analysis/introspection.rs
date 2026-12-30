//! Model introspection: dependency tracing, formula explanation, and tree visualization.

use finstack_quant_core::dates::PeriodId;
use finstack_quant_core::expr::BinOp;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_statements::dsl::StmtExpr;
use finstack_quant_statements::evaluator::{CellSource, DependencyGraph, StatementResult};
use finstack_quant_statements::types::{FinancialModelSpec, ForecastSpec, NodeType};
use finstack_quant_statements::{Error, Result};
use indexmap::IndexSet;
use serde::{Deserialize, Serialize};

// Dependency tracing

/// Traces dependencies between nodes in a financial model.
///
/// The tracer uses the dependency graph to identify which nodes a given node
/// depends on (direct and transitive) and which nodes depend on it.
///
/// # Examples
///
/// ```rust
/// # use finstack_quant_statements::builder::ModelBuilder;
/// # use finstack_quant_statements::evaluator::DependencyGraph;
/// # use finstack_quant_statements_analytics::analysis::DependencyTracer;
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let model = {
///     let mut model_builder = ModelBuilder::new("demo");
///     model_builder.periods("2025Q1..Q2", None)?;
///     model_builder.compute("revenue", "100000")?;
///     model_builder.compute("cogs", "revenue * 0.4")?;
///     model_builder.compute("gross_profit", "revenue - cogs")?;
///     model_builder.build()?
/// };
///
/// let graph = DependencyGraph::from_model(&model)?;
/// let tracer = DependencyTracer::new(&model, &graph);
///
/// // Get direct dependencies
/// let deps = tracer.direct_dependencies("gross_profit")?;
/// assert_eq!(deps.len(), 2);
/// assert!(deps.contains(&"revenue"));
/// assert!(deps.contains(&"cogs"));
/// # Ok(())
/// # }
/// ```
pub struct DependencyTracer<'a> {
    model: &'a FinancialModelSpec,
    graph: &'a DependencyGraph,
}

impl<'a> DependencyTracer<'a> {
    /// Create a new dependency tracer.
    ///
    /// # Arguments
    ///
    /// * `model` - Financial model specification
    /// * `graph` - Pre-built dependency graph
    pub fn new(model: &'a FinancialModelSpec, graph: &'a DependencyGraph) -> Self {
        Self { model, graph }
    }

    /// Get all direct dependencies for a node.
    ///
    /// Returns the nodes that this node directly references in its formula.
    ///
    /// # Arguments
    ///
    /// * `node_id` - Node identifier to inspect
    ///
    /// # Returns
    ///
    /// Vector of node IDs that are direct dependencies
    ///
    /// # Errors
    ///
    /// Returns an invalid-input error when `node_id` is absent from the
    /// dependency graph.
    pub fn direct_dependencies(&self, node_id: &str) -> Result<Vec<&str>> {
        let deps = self
            .graph
            .get_dependencies(node_id)
            .ok_or_else(|| Error::node_not_found(node_id))?;

        Ok(deps.iter().map(|s| s.as_str()).collect())
    }

    /// Get all transitive dependencies (recursive).
    ///
    /// Returns all nodes that this node depends on, directly or indirectly.
    ///
    /// # Arguments
    ///
    /// * `node_id` - Node identifier to inspect
    ///
    /// # Returns
    ///
    /// Vector of node IDs in dependency order (dependencies before dependents)
    ///
    /// # Errors
    ///
    /// Returns an error when `node_id` or a traversed dependency is absent, or
    /// when the graph contains a dependency cycle.
    pub fn all_dependencies(&self, node_id: &str) -> Result<Vec<String>> {
        let mut all_deps = IndexSet::new();
        let mut visited = IndexSet::new();
        self.collect_transitive_deps_owned(node_id, &mut all_deps, &mut visited)?;
        Ok(all_deps.into_iter().collect())
    }

    /// Get dependency tree as hierarchical structure.
    ///
    /// Builds a tree showing the complete dependency hierarchy for a node.
    ///
    /// # Arguments
    ///
    /// * `node_id` - Root node for the dependency tree
    ///
    /// # Returns
    ///
    /// Dependency tree structure suitable for visualization
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use finstack_quant_statements::builder::ModelBuilder;
    /// # use finstack_quant_statements::evaluator::DependencyGraph;
    /// # use finstack_quant_statements_analytics::analysis::DependencyTracer;
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// # let model = {
    /// #     let mut model_builder = ModelBuilder::new("demo");
    /// #     model_builder.periods("2025Q1..Q2", None)?;
    /// #     model_builder.compute("a", "10")?;
    /// #     model_builder.compute("b", "a * 2")?;
    /// #     model_builder.compute("c", "a + b")?;
    /// #     model_builder.build()?
    /// # };
    /// # let graph = DependencyGraph::from_model(&model)?;
    /// let tracer = DependencyTracer::new(&model, &graph);
    /// let tree = tracer.dependency_tree("c")?;
    ///
    /// assert_eq!(tree.node_id, "c");
    /// assert_eq!(tree.children.len(), 2);
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// Returns an error when `node_id` or a reachable dependency is absent, or
    /// when a cycle prevents construction of a finite tree.
    pub fn dependency_tree(&self, node_id: &str) -> Result<DependencyTree> {
        let mut visited = IndexSet::new();
        self.build_tree(node_id, &mut visited)
    }

    /// Render a node's dependency tree as ASCII text.
    ///
    /// Equivalent to [`render_tree_ascii`] applied to [`Self::dependency_tree`]:
    /// the root on the first line, then one line per dependency drawn with
    /// `├──` / `└──` connectors and indented by depth, each followed by its
    /// formula in parentheses when it has one.
    ///
    /// # Arguments
    ///
    /// * `node_id` - Root node for the dependency tree
    ///
    /// # Returns
    ///
    /// Multi-line ASCII tree, one node per line, ending with a newline.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # use finstack_quant_statements::builder::ModelBuilder;
    /// # use finstack_quant_statements::evaluator::DependencyGraph;
    /// # use finstack_quant_statements_analytics::analysis::DependencyTracer;
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// # let model = {
    /// #     let mut model_builder = ModelBuilder::new("demo");
    /// #     model_builder.periods("2025Q1..Q2", None)?;
    /// #     model_builder.compute("a", "10")?;
    /// #     model_builder.compute("b", "a * 2")?;
    /// #     model_builder.build()?
    /// # };
    /// # let graph = DependencyGraph::from_model(&model)?;
    /// let tracer = DependencyTracer::new(&model, &graph);
    /// assert_eq!(tracer.dependency_tree_text("b")?, "b (a * 2)\n└── a (10)\n");
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// Returns an error when `node_id` or a reachable dependency is absent, or
    /// when a cycle prevents construction of a finite tree.
    pub fn dependency_tree_text(&self, node_id: &str) -> Result<String> {
        Ok(render_tree_ascii(&self.dependency_tree(node_id)?))
    }

    /// Render a dependency tree annotated with evaluated values.
    ///
    /// # Arguments
    ///
    /// * `results` - Evaluated statements supplying values keyed by node and period.
    /// * `node_id` - Identifier of the root node whose dependencies are traced.
    /// * `period` - Financial period whose values annotate the tree. Nodes with missing
    ///   values remain in the output without an annotation.
    ///
    /// # Returns
    ///
    /// A multiline dependency tree with available values rounded to two decimal places.
    ///
    /// # Errors
    ///
    /// Returns an error if the root or a reachable node is absent, or if a cycle
    /// prevents construction of a finite tree.
    pub fn dependency_tree_detailed(
        &self,
        results: &StatementResult,
        node_id: &str,
        period: &PeriodId,
    ) -> Result<String> {
        Ok(render_tree_detailed(
            &self.dependency_tree(node_id)?,
            results,
            period,
        ))
    }

    /// Get nodes that depend on this node (reverse dependencies).
    ///
    /// # Arguments
    ///
    /// * `node_id` - Node identifier to inspect
    ///
    /// # Returns
    ///
    /// Vector of node IDs that depend on this node
    ///
    /// # Errors
    ///
    /// Returns an invalid-input error when `node_id` is absent from the graph.
    pub fn dependents(&self, node_id: &str) -> Result<Vec<&str>> {
        let deps = self
            .graph
            .dependents
            .get(node_id)
            .ok_or_else(|| Error::node_not_found(node_id))?;

        Ok(deps.iter().map(|s| s.as_str()).collect())
    }

    fn collect_transitive_deps_owned(
        &self,
        node_id: &str,
        all_deps: &mut IndexSet<String>,
        visited: &mut IndexSet<String>,
    ) -> Result<()> {
        if visited.contains(node_id) {
            return Ok(());
        }
        visited.insert(node_id.to_string());

        let direct_deps = self.direct_dependencies(node_id)?;

        for dep_id in direct_deps {
            self.collect_transitive_deps_owned(dep_id, all_deps, visited)?;
            all_deps.insert(dep_id.to_string());
        }

        Ok(())
    }

    fn build_tree(&self, node_id: &str, visited: &mut IndexSet<String>) -> Result<DependencyTree> {
        let node_spec = self
            .model
            .nodes
            .get(node_id)
            .ok_or_else(|| Error::node_not_found(node_id))?;

        let formula = node_spec.formula_text.clone();
        let deps = self.direct_dependencies(node_id)?;

        let mut children = Vec::new();
        for dep_id in deps {
            if visited.contains(dep_id) {
                children.push(DependencyTree {
                    node_id: format!("{} (cycle)", dep_id),
                    formula: None,
                    children: Vec::new(),
                });
            } else {
                visited.insert(dep_id.to_string());
                children.push(self.build_tree(dep_id, visited)?);
                visited.shift_remove(dep_id);
            }
        }

        Ok(DependencyTree {
            node_id: node_id.to_string(),
            formula,
            children,
        })
    }
}

/// Hierarchical dependency tree structure.
///
/// Represents the complete dependency hierarchy for a node, suitable for
/// visualization and analysis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DependencyTree {
    /// Node identifier
    pub node_id: String,

    /// Formula text (if node is calculated)
    pub formula: Option<String>,

    /// Child dependencies
    pub children: Vec<DependencyTree>,
}

// Tree visualization

/// Render dependency tree as ASCII art.
///
/// # Arguments
///
/// * `tree` - Dependency tree to render
///
/// # Returns
///
/// ASCII representation suitable for console output
///
/// # Examples
///
/// ```rust
/// # use finstack_quant_statements::builder::ModelBuilder;
/// # use finstack_quant_statements::evaluator::DependencyGraph;
/// # use finstack_quant_statements_analytics::analysis::{DependencyTracer, render_tree_ascii};
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// # let model = {
/// #     let mut model_builder = ModelBuilder::new("demo");
/// #     model_builder.periods("2025Q1..Q2", None)?;
/// #     model_builder.compute("revenue", "100000")?;
/// #     model_builder.compute("cogs", "revenue * 0.4")?;
/// #     model_builder.compute("gross_profit", "revenue - cogs")?;
/// #     model_builder.build()?
/// # };
/// # let graph = DependencyGraph::from_model(&model)?;
/// let tracer = DependencyTracer::new(&model, &graph);
/// let tree = tracer.dependency_tree("gross_profit")?;
///
/// let ascii = render_tree_ascii(&tree);
/// assert_eq!(
///     ascii,
///     "gross_profit (revenue - cogs)\n\
///      ├── revenue (100000)\n\
///      └── cogs (revenue * 0.4)\n    \
///      └── revenue (100000)\n"
/// );
/// # Ok(())
/// # }
/// ```
pub fn render_tree_ascii(tree: &DependencyTree) -> String {
    let mut output = String::new();
    render_tree_lines(tree, &mut output, "", None, &|node| match &node.formula {
        Some(formula) => format!("{} ({})", node.node_id, formula),
        None => node.node_id.clone(),
    });
    output
}

/// Render dependency tree with values from results.
///
/// # Arguments
///
/// * `tree` - Dependency tree to render
/// * `results` - Evaluation results containing node values
/// * `period` - Period to display values for
///
/// # Returns
///
/// ASCII tree with values
///
/// # Examples
///
/// ```rust
/// # use finstack_quant_statements::builder::ModelBuilder;
/// # use finstack_quant_statements::evaluator::{DependencyGraph, Evaluator};
/// # use finstack_quant_statements_analytics::analysis::{DependencyTracer, render_tree_detailed};
/// # use finstack_quant_core::dates::PeriodId;
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// # let model = {
/// #     let mut model_builder = ModelBuilder::new("demo");
/// #     model_builder.periods("2025Q1..Q2", None)?;
/// #     model_builder.compute("revenue", "100000")?;
/// #     model_builder.compute("cogs", "revenue * 0.4")?;
/// #     model_builder.compute("gross_profit", "revenue - cogs")?;
/// #     model_builder.build()?
/// # };
/// # let mut evaluator = Evaluator::new();
/// # let results = evaluator.evaluate(&model)?;
/// # let graph = DependencyGraph::from_model(&model)?;
/// let tracer = DependencyTracer::new(&model, &graph);
/// let tree = tracer.dependency_tree("gross_profit")?;
///
/// let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
/// let detailed = render_tree_detailed(&tree, &results, &period);
/// assert_eq!(
///     detailed,
///     "gross_profit = 60000.00\n\
///      ├── revenue = 100000.00\n\
///      └── cogs = 40000.00\n    \
///      └── revenue = 100000.00\n"
/// );
/// # Ok(())
/// # }
/// ```
pub fn render_tree_detailed(
    tree: &DependencyTree,
    results: &StatementResult,
    period: &PeriodId,
) -> String {
    let mut output = String::new();
    render_tree_lines(
        tree,
        &mut output,
        "",
        None,
        &|node| match crate::cell_amount(results, &node.node_id, period) {
            Ok(value) => format!("{} = {:.2}", node.node_id, value.value()),
            Err(crate::CellGap::Absent) => node.node_id.clone(),
            Err(gap) => format!("{} {gap}", node.node_id),
        },
    );
    output
}

/// Write `tree` as one line per node: the root bare, every descendant behind
/// its parent's `prefix` plus a `├── ` / `└── ` connector. `is_last` is `None`
/// for the root and `Some(last)` for a child.
fn render_tree_lines(
    tree: &DependencyTree,
    output: &mut String,
    prefix: &str,
    is_last: Option<bool>,
    label: &dyn Fn(&DependencyTree) -> String,
) {
    if let Some(last) = is_last {
        output.push_str(prefix);
        output.push_str(if last { "└── " } else { "├── " });
    }
    output.push_str(&label(tree));
    output.push('\n');

    let child_prefix = match is_last {
        None => String::new(),
        Some(last) => format!("{prefix}{}", if last { "    " } else { "│   " }),
    };
    let child_count = tree.children.len();
    for (i, child) in tree.children.iter().enumerate() {
        render_tree_lines(
            child,
            output,
            &child_prefix,
            Some(i + 1 == child_count),
            label,
        );
    }
}

// Formula explanation

/// Explain how a node's value was calculated for one period.
///
/// Breaks the node's formula down into the dependency values that produced
/// its result.
///
/// # Arguments
///
/// * `model` - Financial model specification the results were evaluated from.
/// * `results` - Evaluation results holding the node's value.
/// * `node_id` - Node to explain.
/// * `period` - Period to explain.
///
/// # Returns
///
/// Detailed explanation of the calculation.
///
/// # Errors
///
/// Returns an invalid-input error when the model has no such node or the
/// supplied evaluation results contain no value for it in `period`.
///
/// # Examples
///
/// ```rust
/// # use finstack_quant_statements::builder::ModelBuilder;
/// # use finstack_quant_statements::evaluator::Evaluator;
/// # use finstack_quant_statements_analytics::analysis::explain_formula;
/// # use finstack_quant_core::dates::PeriodId;
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let model = {
///     let mut model_builder = ModelBuilder::new("demo");
///     model_builder.periods("2025Q1..Q2", None)?;
///     model_builder.compute("revenue", "100000")?;
///     model_builder.compute("cogs", "revenue * 0.4")?;
///     model_builder.compute("gross_profit", "revenue - cogs")?;
///     model_builder.build()?
/// };
///
/// let mut evaluator = Evaluator::new();
/// let results = evaluator.evaluate(&model)?;
///
/// let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
/// let explanation = explain_formula(&model, &results, "gross_profit", &period)?;
///
/// println!("{}", explanation.to_text());
/// // Output:
/// // gross_profit [2025Q1] = 60,000
/// // Formula: revenue - cogs
/// // Type: Calculated
/// # Ok(())
/// # }
/// ```
pub fn explain_formula(
    model: &FinancialModelSpec,
    results: &StatementResult,
    node_id: &str,
    period: &PeriodId,
) -> Result<Explanation> {
    FormulaExplainer { model, results }.explain(node_id, period)
}

/// The model and results a formula explanation reads from.
struct FormulaExplainer<'a> {
    model: &'a FinancialModelSpec,
    results: &'a StatementResult,
}

impl<'a> FormulaExplainer<'a> {
    fn explain(&self, node_id: &str, period: &PeriodId) -> Result<Explanation> {
        let node_spec = self
            .model
            .nodes
            .get(node_id)
            .ok_or_else(|| Error::node_not_found(node_id))?;

        let final_value = crate::cell_amount(self.results, node_id, period)
            .map(|value| value.value())
            .map_err(|gap| {
                Error::missing_data(format!(
                    "No result for node '{node_id}' in period '{period}': the cell {gap}"
                ))
            })?;

        let source = self.results.get_source(node_id, period);
        // The formula's components explain the value only when the formula
        // produced it. A result without a source map (hand-built, or
        // serialized before sources were recorded) is explained from the
        // formula, as before.
        let breakdown = match (source, &node_spec.formula_text) {
            (Some(CellSource::Formula) | None, Some(formula)) => {
                self.build_breakdown(period, formula)?
            }
            _ => Vec::new(),
        };
        let forecast = match source {
            Some(CellSource::Forecast) => node_spec.forecast.clone(),
            _ => None,
        };

        Ok(Explanation {
            node_id: node_id.to_string(),
            period_id: *period,
            final_value,
            node_type: node_spec.node_type,
            source,
            forecast,
            formula_text: node_spec.formula_text.clone(),
            breakdown,
        })
    }

    /// Value a formula reference resolved to in `period`: a node value, or a
    /// `cs.<component>.<instrument_or_total>` capital-structure component.
    fn component_value(&self, identifier: &str, period: &PeriodId) -> Option<f64> {
        let Some(reference) = identifier.strip_prefix("cs.") else {
            return crate::cell_value(self.results, identifier, period);
        };
        let (component, instrument_or_total) = reference.split_once('.')?;
        self.results
            .cs_cashflows
            .as_ref()?
            .get_component(component, instrument_or_total, period)
            .ok()
    }

    fn build_breakdown(&self, period: &PeriodId, formula: &str) -> Result<Vec<ExplanationStep>> {
        // A pure sum/difference of references is a complete step trace: one
        // signed step per term, in formula order.
        let ast = finstack_quant_statements::dsl::parse_formula(formula)?;
        let mut terms = Vec::new();
        if collect_additive_terms(&ast, true, &mut terms) {
            let steps: Option<Vec<ExplanationStep>> = terms
                .into_iter()
                .map(|(component, positive)| {
                    let value = self.component_value(&component, period)?;
                    Some(ExplanationStep {
                        component,
                        value,
                        operation: Some(if positive { "+" } else { "-" }.to_string()),
                    })
                })
                .collect();
            if let Some(steps) = steps {
                return Ok(steps);
            }
        }

        // Otherwise list each referenced component once, without an operation,
        // at the period the formula reads it in: a reference under
        // `lag(x, n)` / `shift(x, n)` is listed as `lag(x, n)` with its value
        // `n` periods back.
        let mut references = IndexSet::new();
        collect_period_references(&ast, 0, "", &mut references);
        let calendar = self.model.periods.get_calendar();
        Ok(references
            .into_iter()
            .filter_map(|(identifier, offset, func)| {
                let read_period = if offset == 0 {
                    *period
                } else {
                    period.shift(-offset, calendar).ok()?
                };
                let value = self.component_value(&identifier, &read_period)?;
                let component = if offset == 0 {
                    identifier
                } else {
                    format!("{func}({identifier}, {offset})")
                };
                Some(ExplanationStep {
                    component,
                    value,
                    operation: None,
                })
            })
            .collect())
    }
}

/// Collect every reference of `expr` with the number of periods back it is
/// read, as `(identifier, offset, lag_function)`.
///
/// `lag(x, n)` and `shift(x, n)` with a non-negative integer literal `n` read
/// their first argument `n` periods back (nested offsets add). The first
/// argument of a lag with any other offset is read at a period only known at
/// evaluation time, so its references are omitted; the offset expression
/// itself is read in the current period. Every other function reads its
/// arguments in the explained period.
fn collect_period_references(
    expr: &StmtExpr,
    offset: i32,
    lag_function: &str,
    references: &mut IndexSet<(String, i32, String)>,
) {
    match expr {
        StmtExpr::Literal(_) => {}
        StmtExpr::NodeRef(name) => {
            references.insert((name.as_str().to_string(), offset, lag_function.to_string()));
        }
        StmtExpr::CsRef { component, scope } => {
            references.insert((
                format!("cs.{component}.{scope}"),
                offset,
                lag_function.to_string(),
            ));
        }
        StmtExpr::AsMoney { value, .. } => {
            collect_period_references(value, offset, lag_function, references);
        }
        StmtExpr::UnaryOp { operand, .. } => {
            collect_period_references(operand, offset, lag_function, references);
        }
        StmtExpr::BinOp { left, right, .. } => {
            collect_period_references(left, offset, lag_function, references);
            collect_period_references(right, offset, lag_function, references);
        }
        StmtExpr::IfThenElse {
            condition,
            then_expr,
            else_expr,
        } => {
            for branch in [condition, then_expr, else_expr] {
                collect_period_references(branch, offset, lag_function, references);
            }
        }
        StmtExpr::Call { func, args } if func == "lag" || func == "shift" => {
            let literal_offset = match args.get(1) {
                Some(StmtExpr::Literal(n))
                    if *n >= 0.0 && n.fract() == 0.0 && *n <= f64::from(i32::MAX) =>
                {
                    Some(*n as i32)
                }
                _ => None,
            };
            if let (Some(first), Some(n)) = (args.first(), literal_offset) {
                let (total, name) = if n == 0 {
                    (offset, lag_function)
                } else {
                    (offset.saturating_add(n), func.as_str())
                };
                collect_period_references(first, total, name, references);
            }
            for arg in args.iter().skip(1) {
                collect_period_references(arg, offset, lag_function, references);
            }
        }
        StmtExpr::Call { args, .. } => {
            for arg in args {
                collect_period_references(arg, offset, lag_function, references);
            }
        }
    }
}

/// Flatten `expr` into signed reference terms when it is built only from `+`,
/// `-` and node / capital-structure references.
///
/// Returns `false` (leaving `terms` unspecified) for any other expression.
fn collect_additive_terms(
    expr: &StmtExpr,
    positive: bool,
    terms: &mut Vec<(String, bool)>,
) -> bool {
    match expr {
        StmtExpr::NodeRef(name) => {
            terms.push((name.as_str().to_string(), positive));
            true
        }
        StmtExpr::CsRef { component, scope } => {
            terms.push((format!("cs.{component}.{scope}"), positive));
            true
        }
        StmtExpr::BinOp {
            op: op @ (BinOp::Add | BinOp::Sub),
            left,
            right,
        } => {
            let right_positive = positive == matches!(op, BinOp::Add);
            collect_additive_terms(left, positive, terms)
                && collect_additive_terms(right, right_positive, terms)
        }
        _ => false,
    }
}

/// Detailed explanation of a node's calculation.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Explanation {
    /// Node identifier
    pub node_id: String,

    /// Period being explained
    pub period_id: PeriodId,

    /// Final calculated value; non-finite values serialize as `"nan"`,
    /// `"inf"` or `"-inf"`.
    #[serde(with = "finstack_quant_core::wire::non_finite_f64")]
    #[schemars(with = "finstack_quant_core::wire::NonFiniteF64Wire")]
    pub final_value: f64,

    /// Type of node (Value, Calculated, etc.)
    pub node_type: NodeType,

    /// Value source selected for the cell under the
    /// `Value > Forecast > Formula` precedence: `value` (the explicit value
    /// stored on the node), `forecast` or `formula`.
    ///
    /// Read from the result cell; `None` when no source was selected (a
    /// masked or missing cell, or one left unavailable before a source was
    /// chosen) and for hand-built results.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<CellSource>,

    /// The node's forecast specification (method and parameters) when
    /// `source` is `forecast`; `None` for every other source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forecast: Option<ForecastSpec>,

    /// Formula text (if calculated). Present whenever the node has a
    /// formula, including when `source` shows that an explicit value or a
    /// forecast took precedence over it.
    pub formula_text: Option<String>,

    /// Components of the formula with the values they resolved to in this
    /// period, including `cs.<component>.<instrument_or_total>`
    /// capital-structure references.
    ///
    /// Populated only when the formula produced the value (`source` is
    /// `formula`, or unknown). Empty when `source` is `value` or
    /// `forecast`: the formula was not evaluated, and `source` /
    /// `forecast` describe where the value came from. When the formula is a
    /// pure sum/difference of references there is one step per term, in
    /// formula order, each with `operation` `"+"` or `"-"`, and the signed
    /// values sum to `final_value`. For any other formula each referenced
    /// component is listed once with `operation` unset; a reference read
    /// through `lag(x, n)` / `shift(x, n)` with a literal `n` is listed as
    /// `lag(x, n)` with its value `n` periods back (omitted when that period
    /// has no value), and a reference under a computed lag offset is omitted.
    pub breakdown: Vec<ExplanationStep>,
}

impl Explanation {
    /// Export ordered formula components, numeric values and signed operations.
    ///
    /// A nonfinite component value or an unspecified operation is null.
    ///
    /// # Errors
    ///
    /// Returns a validation error for inconsistent column names or lengths.
    pub fn to_table(&self) -> finstack_quant_core::Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "component",
                    TableColumnData::NullableString(
                        self.breakdown
                            .iter()
                            .map(|step| Some(step.component.clone()))
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "value",
                    TableColumnData::NullableFloat64(
                        self.breakdown
                            .iter()
                            .map(|step| step.value.is_finite().then_some(step.value))
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "operation",
                    TableColumnData::NullableString(
                        self.breakdown
                            .iter()
                            .map(|step| step.operation.clone())
                            .collect(),
                    ),
                ),
            ],
            Default::default(),
        )
    }
}

impl finstack_quant_core::wire::NonFiniteFields for Explanation {
    const NON_FINITE_FIELDS: &'static [&'static str] = &["final_value"];
}

impl Explanation {
    /// Convert explanation to detailed string format.
    ///
    /// # Returns
    ///
    /// Human-readable explanation of the calculation
    pub fn to_text(&self) -> String {
        let mut output = String::new();

        output.push_str(&format!(
            "{} [{}] = {:.2}\n",
            self.node_id, self.period_id, self.final_value
        ));

        if let Some(formula) = &self.formula_text {
            output.push_str(&format!("Formula: {}\n", formula));
        }

        output.push_str(&format!("Type: {:?}\n", self.node_type));

        if let Some(source) = self.source {
            output.push_str(&format!("Source: {}\n", source.as_str()));
        }
        if let Some(forecast) = &self.forecast {
            output.push_str(&format!("Forecast: {:?}", forecast.method()));
            if !forecast.params().is_empty() {
                let params: Vec<String> = forecast
                    .params()
                    .iter()
                    .map(|(name, value)| format!("{name}={value}"))
                    .collect();
                output.push_str(&format!(" ({})", params.join(", ")));
            }
            output.push('\n');
        }

        if !self.breakdown.is_empty() {
            output.push_str("\nComponents:\n");
            for step in &self.breakdown {
                match &step.operation {
                    Some(operation) => output.push_str(&format!(
                        "  {} {} = {:.2}\n",
                        operation, step.component, step.value
                    )),
                    None => {
                        output.push_str(&format!("  {} = {:.2}\n", step.component, step.value));
                    }
                }
            }
        }

        output
    }
}

/// Step in a calculation breakdown.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ExplanationStep {
    /// Component identifier: a node id (e.g. `"revenue"`), a
    /// `cs.<component>.<instrument_or_total>` reference, or `lag(<id>, n)` /
    /// `shift(<id>, n)` for a reference the formula reads `n` periods back,
    /// whose `value` is then the value `n` periods back.
    pub component: String,

    /// Value of the component; non-finite values serialize as `"nan"`,
    /// `"inf"` or `"-inf"`.
    #[serde(with = "finstack_quant_core::wire::non_finite_f64")]
    #[schemars(with = "finstack_quant_core::wire::NonFiniteF64Wire")]
    pub value: f64,

    /// Sign with which the component enters the formula: `"+"` or `"-"`.
    ///
    /// Set only when the formula is a pure sum/difference of references, in
    /// which case the signed step values sum to the explained value; unset
    /// for any other formula.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operation: Option<String>,
}

impl finstack_quant_core::wire::NonFiniteFields for ExplanationStep {
    const NON_FINITE_FIELDS: &'static [&'static str] = &["value"];
}
