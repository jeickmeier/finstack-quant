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
    /// assert_eq!(tree.depth(), 2);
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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DependencyTree {
    /// Node identifier
    pub node_id: String,

    /// Formula text (if node is calculated)
    pub formula: Option<String>,

    /// Child dependencies
    pub children: Vec<DependencyTree>,
}

impl DependencyTree {
    /// Get the maximum depth of the tree.
    ///
    /// # Returns
    ///
    /// Maximum depth (0 for a leaf node, 1 for a node with children, etc.)
    pub fn depth(&self) -> usize {
        if self.children.is_empty() {
            0
        } else {
            1 + self.children.iter().map(|c| c.depth()).max().unwrap_or(0)
        }
    }

    /// Count total number of nodes in the tree.
    ///
    /// # Returns
    ///
    /// Total node count including this node and all descendants
    pub fn node_count(&self) -> usize {
        1 + self.children.iter().map(|c| c.node_count()).sum::<usize>()
    }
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
        &|node| match crate::cell_float(results, &node.node_id, period) {
            Some(value) => format!("{} = {:.2}", node.node_id, value),
            None => node.node_id.clone(),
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

        let final_value = crate::cell_float(self.results, node_id, period).ok_or_else(|| {
            Error::missing_data(format!(
                "No result for node '{}' in period '{}'",
                node_id, period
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
            return crate::cell_float(self.results, identifier, period);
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

        // Otherwise list each referenced component once, without an operation.
        let identifiers = finstack_quant_statements::dsl::extract_all_identifiers(formula)?;
        Ok(identifiers
            .into_iter()
            .filter_map(|component| {
                let value = self.component_value(&component, period)?;
                Some(ExplanationStep {
                    component,
                    value,
                    operation: None,
                })
            })
            .collect())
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
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct Explanation {
    /// Node identifier
    pub node_id: String,

    /// Period being explained
    pub period_id: PeriodId,

    /// Final calculated value; non-finite values serialize as `"nan"`,
    /// `"inf"` or `"-inf"`.
    #[serde(with = "finstack_quant_core::wire::non_finite_f64")]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::NonFiniteF64Wire")
    )]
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
    /// component is listed once with `operation` unset.
    pub breakdown: Vec<ExplanationStep>,
}

impl Explanation {
    /// Export ordered formula components, numeric values and signed operations.
    ///
    /// A nonfinite component value or an unspecified operation is null.
    #[must_use]
    pub fn to_table(&self) -> TableEnvelope {
        TableEnvelope {
            row_count: self.breakdown.len(),
            columns: vec![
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
            metadata: Default::default(),
        }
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
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ExplanationStep {
    /// Component identifier (e.g., "revenue")
    pub component: String,

    /// Value of the component; non-finite values serialize as `"nan"`,
    /// `"inf"` or `"-inf"`.
    #[serde(with = "finstack_quant_core::wire::non_finite_f64")]
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::NonFiniteF64Wire")
    )]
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

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::wire::NonFiniteFields;
    use finstack_quant_statements::builder::ModelBuilder;
    use finstack_quant_statements::evaluator::Evaluator;
    use finstack_quant_statements::types::AmountOrScalar;

    /// Keys of `value` that carry the `"nan"` sentinel string.
    fn sentinel_keys(value: &serde_json::Value) -> Vec<String> {
        let mut keys: Vec<String> = value
            .as_object()
            .expect("object")
            .iter()
            .filter(|(_, field)| field.as_str() == Some("nan"))
            .map(|(key, _)| key.clone())
            .collect();
        keys.sort_unstable();
        keys
    }

    /// `NON_FINITE_FIELDS` names exactly the NaN-carrying keys that
    /// serialize as sentinel strings, for the explanation and its steps.
    #[test]
    fn non_finite_fields_match_the_serde_attributes() {
        let step = ExplanationStep {
            component: "revenue".into(),
            value: f64::NAN,
            operation: Some("+".into()),
        };
        let explanation = Explanation {
            node_id: "ebitda".into(),
            period_id: "2025Q1".parse().expect("period"),
            final_value: f64::NAN,
            node_type: NodeType::Calculated,
            source: None,
            forecast: None,
            formula_text: None,
            breakdown: vec![step.clone()],
        };
        let json = serde_json::to_value(&explanation).expect("serialize");
        assert_eq!(sentinel_keys(&json), Explanation::NON_FINITE_FIELDS);
        let json = serde_json::to_value(&step).expect("serialize");
        assert_eq!(sentinel_keys(&json), ExplanationStep::NON_FINITE_FIELDS);
    }

    #[test]
    fn test_direct_dependencies() {
        let model = {
            let mut model_builder_1 = ModelBuilder::new("test");
            model_builder_1
                .periods("2025Q1..Q2", None)
                .expect("valid operation");
            model_builder_1.compute("a", "10").expect("valid operation");
            model_builder_1
                .compute("b", "a * 2")
                .expect("valid operation");
            model_builder_1
                .compute("c", "a + b")
                .expect("valid operation");
            model_builder_1.build().expect("valid operation")
        };

        let graph = DependencyGraph::from_model(&model).expect("should build dependency graph");
        let tracer = DependencyTracer::new(&model, &graph);

        let deps_a = tracer
            .direct_dependencies("a")
            .expect("should get dependencies");
        assert_eq!(deps_a.len(), 0);

        let deps_b = tracer
            .direct_dependencies("b")
            .expect("should get dependencies");
        assert_eq!(deps_b.len(), 1);
        assert!(deps_b.contains(&"a"));

        let deps_c = tracer
            .direct_dependencies("c")
            .expect("should get dependencies");
        assert_eq!(deps_c.len(), 2);
        assert!(deps_c.contains(&"a"));
        assert!(deps_c.contains(&"b"));
    }

    #[test]
    fn test_all_dependencies() {
        let model = {
            let mut model_builder_1 = ModelBuilder::new("test");
            model_builder_1
                .periods("2025Q1..Q2", None)
                .expect("valid operation");
            model_builder_1.compute("a", "10").expect("valid operation");
            model_builder_1
                .compute("b", "a * 2")
                .expect("valid operation");
            model_builder_1
                .compute("c", "b + 5")
                .expect("valid operation");
            model_builder_1
                .compute("d", "c - a")
                .expect("valid operation");
            model_builder_1.build().expect("valid operation")
        };

        let graph = DependencyGraph::from_model(&model).expect("should build dependency graph");
        let tracer = DependencyTracer::new(&model, &graph);

        let deps = tracer
            .all_dependencies("d")
            .expect("should get all dependencies");
        assert_eq!(deps.len(), 3);
        assert!(deps.contains(&"a".to_string()));
        assert!(deps.contains(&"b".to_string()));
        assert!(deps.contains(&"c".to_string()));
    }

    #[test]
    fn test_dependency_tree() {
        let model = {
            let mut model_builder_1 = ModelBuilder::new("test");
            model_builder_1
                .periods("2025Q1..Q2", None)
                .expect("valid operation");
            model_builder_1
                .compute("revenue", "100000")
                .expect("valid operation");
            model_builder_1
                .compute("cogs", "revenue * 0.4")
                .expect("valid operation");
            model_builder_1
                .compute("gross_profit", "revenue - cogs")
                .expect("valid operation");
            model_builder_1.build().expect("valid operation")
        };

        let graph = DependencyGraph::from_model(&model).expect("should build dependency graph");
        let tracer = DependencyTracer::new(&model, &graph);

        let tree = tracer
            .dependency_tree("gross_profit")
            .expect("should build dependency tree");
        assert_eq!(tree.node_id, "gross_profit");
        assert_eq!(tree.children.len(), 2);
        assert_eq!(tree.depth(), 2);
        assert_eq!(tree.node_count(), 4);
    }

    #[test]
    fn test_dependents() {
        let model = {
            let mut model_builder_1 = ModelBuilder::new("test");
            model_builder_1
                .periods("2025Q1..Q2", None)
                .expect("valid operation");
            model_builder_1.compute("a", "10").expect("valid operation");
            model_builder_1
                .compute("b", "a * 2")
                .expect("valid operation");
            model_builder_1
                .compute("c", "a + 5")
                .expect("valid operation");
            model_builder_1.build().expect("valid operation")
        };

        let graph = DependencyGraph::from_model(&model).expect("should build dependency graph");
        let tracer = DependencyTracer::new(&model, &graph);

        let dependents = tracer.dependents("a").expect("should get dependents");
        assert_eq!(dependents.len(), 2);
        assert!(dependents.contains(&"b"));
        assert!(dependents.contains(&"c"));

        let dependents_b = tracer.dependents("b").expect("should get dependents");
        assert_eq!(dependents_b.len(), 0);
    }

    #[test]
    fn test_node_not_found() {
        let model = {
            let mut model_builder_1 = ModelBuilder::new("test");
            model_builder_1
                .periods("2025Q1..Q2", None)
                .expect("valid operation");
            model_builder_1.compute("a", "10").expect("valid operation");
            model_builder_1.build().expect("valid operation")
        };

        let graph = DependencyGraph::from_model(&model).expect("should build dependency graph");
        let tracer = DependencyTracer::new(&model, &graph);

        let result = tracer.direct_dependencies("nonexistent");
        assert!(result.is_err());
    }

    #[test]
    fn test_render_tree_ascii() {
        let model = {
            let mut model_builder_1 = ModelBuilder::new("test");
            model_builder_1
                .periods("2025Q1..Q2", None)
                .expect("test should succeed");
            model_builder_1
                .compute("a", "10")
                .expect("test should succeed");
            model_builder_1
                .compute("b", "a * 2")
                .expect("test should succeed");
            model_builder_1
                .compute("c", "a + b")
                .expect("test should succeed");
            model_builder_1.build().expect("test should succeed")
        };

        let graph = DependencyGraph::from_model(&model).expect("test should succeed");
        let tracer = DependencyTracer::new(&model, &graph);
        let tree = tracer.dependency_tree("c").expect("test should succeed");

        let ascii = render_tree_ascii(&tree);
        assert_eq!(
            ascii, "c (a + b)\n├── a (10)\n└── b (a * 2)\n    └── a (10)\n",
            "children carry connectors and grandchildren are indented"
        );
        assert_eq!(tracer.dependency_tree_text("c").expect("text"), ascii);
        assert_eq!(tree.children.len(), 2);
    }

    /// A deeper tree keeps a `│` rail under a non-last branch.
    #[test]
    fn test_render_tree_ascii_rails_under_open_branches() {
        let tree = DependencyTree {
            node_id: "root".into(),
            formula: None,
            children: vec![
                DependencyTree {
                    node_id: "left".into(),
                    formula: None,
                    children: vec![DependencyTree {
                        node_id: "leaf".into(),
                        formula: None,
                        children: Vec::new(),
                    }],
                },
                DependencyTree {
                    node_id: "right".into(),
                    formula: None,
                    children: Vec::new(),
                },
            ],
        };
        assert_eq!(
            render_tree_ascii(&tree),
            "root\n├── left\n│   └── leaf\n└── right\n"
        );
        let json = serde_json::to_string(&tree).expect("serialize");
        let back: DependencyTree = serde_json::from_str(&json).expect("round trip");
        assert_eq!(back, tree);
    }

    #[test]
    fn test_render_tree_detailed() {
        let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
        let model = {
            let mut model_builder_1 = ModelBuilder::new("test");
            model_builder_1
                .periods("2025Q1..Q2", None)
                .expect("test should succeed");
            model_builder_1
                .compute("revenue", "100000")
                .expect("test should succeed");
            model_builder_1
                .compute("cogs", "revenue * 0.4")
                .expect("test should succeed");
            model_builder_1
                .compute("gross_profit", "revenue - cogs")
                .expect("test should succeed");
            model_builder_1.build().expect("test should succeed")
        };

        let mut evaluator = Evaluator::new();
        let results = evaluator.evaluate(&model).expect("test should succeed");

        let graph = DependencyGraph::from_model(&model).expect("test should succeed");
        let tracer = DependencyTracer::new(&model, &graph);
        let tree = tracer
            .dependency_tree("gross_profit")
            .expect("test should succeed");

        let detailed = render_tree_detailed(&tree, &results, &period);
        assert!(detailed.contains("gross_profit = 60000.00"));
        assert!(detailed.contains("revenue = 100000.00"));
        assert!(detailed.contains("cogs = 40000.00"));
    }

    #[test]
    fn test_render_empty_tree() {
        let model = {
            let mut model_builder_1 = ModelBuilder::new("test");
            model_builder_1
                .periods("2025Q1..Q2", None)
                .expect("test should succeed");
            model_builder_1
                .compute("a", "10")
                .expect("test should succeed");
            model_builder_1.build().expect("test should succeed")
        };

        let graph = DependencyGraph::from_model(&model).expect("test should succeed");
        let tracer = DependencyTracer::new(&model, &graph);
        let tree = tracer.dependency_tree("a").expect("test should succeed");

        let ascii = render_tree_ascii(&tree);
        assert!(ascii.contains("a"));
        assert_eq!(ascii.lines().count(), 1);
    }

    #[test]
    fn test_explain_value_node() {
        let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
        let period2 = PeriodId::quarter(2025, 2).expect("valid period fixture");
        let model = {
            let mut model_builder_1 = ModelBuilder::new("test");
            model_builder_1
                .periods("2025Q1..Q2", None)
                .expect("test should succeed");
            model_builder_1.value(
                "revenue",
                &[
                    (period, AmountOrScalar::scalar(100_000.0)),
                    (period2, AmountOrScalar::scalar(110_000.0)),
                ],
            );
            model_builder_1.build().expect("test should succeed")
        };

        let mut evaluator = Evaluator::new();
        let results = evaluator.evaluate(&model).expect("test should succeed");

        let explanation =
            explain_formula(&model, &results, "revenue", &period).expect("test should succeed");

        assert_eq!(explanation.node_id, "revenue");
        assert_eq!(explanation.final_value, 100_000.0);
        assert!(matches!(explanation.node_type, NodeType::Value));
        assert!(explanation.formula_text.is_none());
        assert!(explanation.breakdown.is_empty());
        // The explanation says where the number came from.
        assert_eq!(explanation.source, Some(CellSource::Value));
        assert!(explanation.forecast.is_none());
        assert!(explanation.to_text().contains("Source: value"));
    }

    /// A forecast cell is explained by its source and forecast spec.
    #[test]
    fn test_explain_forecast_cell() {
        use finstack_quant_statements::types::{ForecastMethod, ForecastSpec};
        let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
        let period2 = PeriodId::quarter(2025, 2).expect("valid period fixture");
        let model = {
            let mut model_builder_1 = ModelBuilder::new("test");
            model_builder_1
                .periods("2025Q1..Q2", Some("2025Q1"))
                .expect("test should succeed");
            model_builder_1.value("revenue", &[(period, AmountOrScalar::scalar(100.0))]);
            model_builder_1.forecast("revenue", ForecastSpec::growth(0.05));
            model_builder_1.build().expect("test should succeed")
        };
        let results = Evaluator::new()
            .evaluate(&model)
            .expect("test should succeed");

        let actual = explain_formula(&model, &results, "revenue", &period).expect("actual");
        assert_eq!(actual.source, Some(CellSource::Value));
        assert!(actual.forecast.is_none());

        let forecast = explain_formula(&model, &results, "revenue", &period2).expect("forecast");
        assert!((forecast.final_value - 105.0).abs() < 1e-9);
        assert_eq!(forecast.source, Some(CellSource::Forecast));
        let spec = forecast.forecast.as_ref().expect("forecast spec");
        assert_eq!(spec.method(), ForecastMethod::GrowthPct);
        assert_eq!(spec.params()["rate"], serde_json::json!(0.05));
        let text = forecast.to_text();
        assert!(text.contains("Source: forecast"), "{text}");
        assert!(
            text.contains("GrowthPct") && text.contains("rate=0.05"),
            "{text}"
        );

        let json = serde_json::to_value(&forecast).expect("serialize");
        assert_eq!(json["source"], serde_json::json!("forecast"));
        let back: Explanation = serde_json::from_value(json).expect("round trip");
        assert_eq!(back.forecast, forecast.forecast);
    }

    /// `cs.*` references are resolved from the result's capital-structure
    /// cashflows and appear as steps.
    #[test]
    fn test_explain_includes_capital_structure_references() {
        use finstack_quant_core::currency::Currency;
        use finstack_quant_core::money::Money;
        use finstack_quant_statements::capital_structure::{
            CapitalStructureCashflows, CashflowBreakdown,
        };

        let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
        let model = {
            let mut model_builder_1 = ModelBuilder::new("test");
            model_builder_1
                .periods("2025Q1..Q1", None)
                .expect("test should succeed");
            model_builder_1.value_money("ebit", &[(period, Money::from((100_i64, Currency::USD)))]);
            // A capital reference names an instrument of the model.
            let mut loan =
                finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan::example(
                )
                .expect("term loan");
            loan.id = "TL".into();
            model_builder_1.add_debt(
                "TL",
                finstack_quant_statements::types::FinancialStatementInstrument::TermLoan(loan),
            );
            model_builder_1
                .compute("pretax", "ebit - cs.interest_expense.TL")
                .expect("test should succeed");
            model_builder_1.build().expect("test should succeed")
        };

        let mut cashflows = CapitalStructureCashflows::new();
        cashflows.by_instrument.insert(
            "TL".into(),
            [(
                period,
                CashflowBreakdown {
                    interest_expense_cash: Money::from((30_i64, Currency::USD)),
                    ..CashflowBreakdown::with_currency(Currency::USD)
                },
            )]
            .into_iter()
            .collect(),
        );
        let mut results = StatementResult::default();
        results
            .set_series("ebit", [(period, 100.0)].into_iter().collect())
            .expect("finite fixture values");
        results
            .set_series("pretax", [(period, 70.0)].into_iter().collect())
            .expect("finite fixture values");
        results.cs_cashflows = Some(cashflows);

        let explanation =
            explain_formula(&model, &results, "pretax", &period).expect("explanation");
        // Hand-built results carry no cell source; the formula is explained.
        assert_eq!(explanation.source, None);
        let steps: Vec<(&str, f64, Option<&str>)> = explanation
            .breakdown
            .iter()
            .map(|step| {
                (
                    step.component.as_str(),
                    step.value,
                    step.operation.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            steps,
            [
                ("ebit", 100.0, Some("+")),
                ("cs.interest_expense.TL", 30.0, Some("-"))
            ]
        );
    }

    /// A sum/difference formula yields a signed step per term that reconciles
    /// to the value; any other formula lists components without an operation.
    #[test]
    fn test_explain_operations_reconcile_for_additive_formulas() {
        let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
        let model = {
            let mut model_builder_1 = ModelBuilder::new("test");
            model_builder_1
                .periods("2025Q1..Q1", None)
                .expect("test should succeed");
            model_builder_1.value("revenue", &[(period, AmountOrScalar::scalar(100.0))]);
            model_builder_1.value("cogs", &[(period, AmountOrScalar::scalar(40.0))]);
            model_builder_1.value("opex", &[(period, AmountOrScalar::scalar(25.0))]);
            model_builder_1.value("other", &[(period, AmountOrScalar::scalar(5.0))]);
            model_builder_1
                .compute("ebit", "revenue - (cogs + opex) + other")
                .expect("test should succeed");
            model_builder_1
                .compute("margin", "ebit / revenue")
                .expect("test should succeed");
            model_builder_1.build().expect("test should succeed")
        };
        let results = Evaluator::new()
            .evaluate(&model)
            .expect("test should succeed");

        let ebit = explain_formula(&model, &results, "ebit", &period).expect("ebit");
        assert_eq!(ebit.source, Some(CellSource::Formula));
        let signed: Vec<(&str, &str)> = ebit
            .breakdown
            .iter()
            .map(|step| {
                (
                    step.component.as_str(),
                    step.operation.as_deref().expect("operation"),
                )
            })
            .collect();
        assert_eq!(
            signed,
            [
                ("revenue", "+"),
                ("cogs", "-"),
                ("opex", "-"),
                ("other", "+")
            ]
        );
        let total: f64 = ebit
            .breakdown
            .iter()
            .map(|step| match step.operation.as_deref() {
                Some("-") => -step.value,
                _ => step.value,
            })
            .sum();
        assert_eq!(total, ebit.final_value);
        assert_eq!(ebit.final_value, 40.0);

        let margin = explain_formula(&model, &results, "margin", &period).expect("margin");
        assert_eq!(margin.breakdown.len(), 2);
        assert!(margin.breakdown.iter().all(|step| step.operation.is_none()));
    }

    #[test]
    fn test_explain_calculated_node() {
        let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
        let period2 = PeriodId::quarter(2025, 2).expect("valid period fixture");
        let model = {
            let mut model_builder_1 = ModelBuilder::new("test");
            model_builder_1
                .periods("2025Q1..Q2", None)
                .expect("test should succeed");
            model_builder_1.value(
                "revenue",
                &[
                    (period, AmountOrScalar::scalar(100_000.0)),
                    (period2, AmountOrScalar::scalar(110_000.0)),
                ],
            );
            model_builder_1
                .compute("cogs", "revenue * 0.4")
                .expect("test should succeed");
            model_builder_1
                .compute("gross_profit", "revenue - cogs")
                .expect("test should succeed");
            model_builder_1.build().expect("test should succeed")
        };

        let mut evaluator = Evaluator::new();
        let results = evaluator.evaluate(&model).expect("test should succeed");

        let explanation = explain_formula(&model, &results, "gross_profit", &period)
            .expect("test should succeed");

        assert_eq!(explanation.node_id, "gross_profit");
        assert_eq!(explanation.final_value, 60_000.0);
        assert!(matches!(explanation.node_type, NodeType::Calculated));
        assert_eq!(explanation.formula_text, Some("revenue - cogs".to_string()));
        assert_eq!(explanation.breakdown.len(), 2);
    }

    /// A `lag` node has no value at the first period; the explanation keeps
    /// the NaN as the `"nan"` sentinel so its serde form round-trips.
    #[test]
    fn test_explain_non_finite_value_round_trips() {
        let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
        let period2 = PeriodId::quarter(2025, 2).expect("valid period fixture");
        let model = {
            let mut model_builder_1 = ModelBuilder::new("test");
            model_builder_1
                .periods("2025Q1..Q2", None)
                .expect("test should succeed");
            model_builder_1.value(
                "revenue",
                &[
                    (period, AmountOrScalar::scalar(100.0)),
                    (period2, AmountOrScalar::scalar(110.0)),
                ],
            );
            model_builder_1
                .compute("lagged", "lag(revenue, 1)")
                .expect("test should succeed");
            model_builder_1.build().expect("test should succeed")
        };
        let results = Evaluator::new()
            .evaluate(&model)
            .expect("test should succeed");
        let explanation =
            explain_formula(&model, &results, "lagged", &period).expect("test should succeed");
        assert!(explanation.final_value.is_nan());

        let json = serde_json::to_value(&explanation).expect("serialize");
        assert_eq!(json["final_value"], serde_json::json!("nan"));
        let back: Explanation = serde_json::from_value(json).expect("sentinel round-trips");
        assert!(back.final_value.is_nan());

        let step: ExplanationStep =
            serde_json::from_str(r#"{"component": "x", "value": "inf"}"#).expect("sentinel step");
        assert_eq!(step.value, f64::INFINITY);
    }

    #[test]
    fn test_explain_to_text() {
        let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
        let period2 = PeriodId::quarter(2025, 2).expect("valid period fixture");
        let model = {
            let mut model_builder_1 = ModelBuilder::new("test");
            model_builder_1
                .periods("2025Q1..Q2", None)
                .expect("test should succeed");
            model_builder_1.value(
                "revenue",
                &[
                    (period, AmountOrScalar::scalar(100_000.0)),
                    (period2, AmountOrScalar::scalar(110_000.0)),
                ],
            );
            model_builder_1
                .compute("cogs", "revenue * 0.4")
                .expect("test should succeed");
            model_builder_1.build().expect("test should succeed")
        };

        let mut evaluator = Evaluator::new();
        let results = evaluator.evaluate(&model).expect("test should succeed");

        let explanation =
            explain_formula(&model, &results, "cogs", &period).expect("test should succeed");

        let detailed = explanation.to_text();
        assert!(detailed.contains("cogs [2025Q1]"));
        assert!(detailed.contains("Formula: revenue * 0.4"));
        assert!(detailed.contains("revenue = 100000.00"));
    }

    #[test]
    fn test_explain_nonexistent_node() {
        let period = PeriodId::quarter(2025, 1).expect("valid period fixture");
        let period2 = PeriodId::quarter(2025, 2).expect("valid period fixture");
        let model = {
            let mut model_builder_1 = ModelBuilder::new("test");
            model_builder_1
                .periods("2025Q1..Q2", None)
                .expect("test should succeed");
            model_builder_1.value(
                "revenue",
                &[
                    (period, AmountOrScalar::scalar(100_000.0)),
                    (period2, AmountOrScalar::scalar(110_000.0)),
                ],
            );
            model_builder_1.build().expect("test should succeed")
        };

        let mut evaluator = Evaluator::new();
        let results = evaluator.evaluate(&model).expect("test should succeed");

        let result = explain_formula(&model, &results, "nonexistent", &period);

        assert!(result.is_err());
    }
}
