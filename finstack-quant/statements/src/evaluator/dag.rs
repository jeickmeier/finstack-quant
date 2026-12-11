//! Dependency graph construction and topological sorting.

use crate::error::{Error, Result};
use crate::types::{FinancialModelSpec, NodeId};
use indexmap::{IndexMap, IndexSet};

/// Dependency graph for nodes in a financial model.
///
/// The graph stores both incoming and outgoing edges so that consumers can
/// traverse dependencies and dependents efficiently. It is primarily used by
/// the evaluator to derive a topological execution order and detect cycles.
#[derive(Debug)]
pub struct DependencyGraph {
    /// Map of node_id → set of dependencies (nodes it depends on)
    pub dependencies: IndexMap<NodeId, IndexSet<NodeId>>,

    /// Map of node_id → set of dependents (nodes that depend on it)
    pub dependents: IndexMap<NodeId, IndexSet<NodeId>>,
}

impl DependencyGraph {
    /// Build a dependency graph from a model specification.
    ///
    /// # Arguments
    /// * `model` - Fully configured [`FinancialModelSpec`](crate::types::FinancialModelSpec)
    ///
    /// # Example
    ///
    /// ```rust
    /// # use finstack_quant_statements::builder::ModelBuilder;
    /// # use finstack_quant_statements::evaluator::DependencyGraph;
    /// let model = {
    ///     let mut model_builder = ModelBuilder::new("demo");
    ///     model_builder.periods("2025Q1..Q2", None)?;
    ///     model_builder.compute("a", "10")?;
    ///     model_builder.compute("b", "a * 2")?;
    ///     model_builder.build()?
    /// };
    ///
    /// let graph = DependencyGraph::from_model(&model)?;
    /// assert!(graph.dependencies["b"].contains("a"));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// `lag()` and `shift()` references are intentionally excluded from direct
    /// dependency edges so a temporal corkscrew can refer to a prior period
    /// without becoming a same-period cycle. Capital-structure `cs.*`
    /// references are also deferred to market-aware evaluation.
    ///
    /// # Errors
    ///
    /// Returns an error if a formula or `where` clause cannot be parsed for
    /// dependency extraction, or if it references an unknown node identifier.
    /// It does not reject cycles; the evaluator orders the graph and rejects
    /// cycles when it prepares the model.
    pub fn from_model(model: &FinancialModelSpec) -> Result<Self> {
        let mut parsed = IndexMap::new();
        for node in model.nodes.values() {
            for source in [&node.formula_text, &node.where_text].into_iter().flatten() {
                if !parsed.contains_key(source) {
                    parsed.insert(source.clone(), crate::dsl::parse_formula(source)?);
                }
            }
        }
        Self::from_parsed(model, &parsed, &mut |_| {})
    }

    /// Build edges from expressions already parsed during semantic validation.
    ///
    /// `on_node` is told the position of each node as its references are
    /// checked, so the caller can locate an unknown reference.
    pub(crate) fn from_parsed(
        model: &FinancialModelSpec,
        parsed: &IndexMap<String, crate::dsl::ast::StmtExpr>,
        on_node: &mut dyn FnMut(usize),
    ) -> Result<Self> {
        Self::validate_formula_references(model, parsed, on_node)?;

        let mut dependencies = IndexMap::new();
        let mut dependents = IndexMap::new();

        for node_id in model.nodes.keys() {
            dependencies.insert(node_id.clone(), IndexSet::new());
            dependents.insert(node_id.clone(), IndexSet::new());
        }

        let all_node_ids: IndexSet<NodeId> = model.nodes.keys().cloned().collect();

        for (node_id, node_spec) in &model.nodes {
            if let Some(formula) = &node_spec.formula_text {
                let node_deps = extract_dependencies(&parsed[formula], &all_node_ids);
                add_dependency_edges(node_id, &node_deps, &mut dependencies, &mut dependents);
            }

            if let Some(where_clause) = &node_spec.where_text {
                let node_deps = extract_dependencies(&parsed[where_clause], &all_node_ids);
                add_dependency_edges(node_id, &node_deps, &mut dependencies, &mut dependents);
            }
        }

        Ok(Self {
            dependencies,
            dependents,
        })
    }

    /// Validate that all identifier references in formulas exist in the model.
    ///
    /// This catches typos and unknown references at build time instead of runtime.
    fn validate_formula_references(
        model: &FinancialModelSpec,
        parsed: &IndexMap<String, crate::dsl::ast::StmtExpr>,
        on_node: &mut dyn FnMut(usize),
    ) -> Result<()> {
        let valid_identifiers: IndexSet<NodeId> = model.nodes.keys().cloned().collect();
        for (index, (node_id, node_spec)) in model.nodes.iter().enumerate() {
            on_node(index);
            if let Some(formula) = &node_spec.formula_text {
                validate_known_identifiers(
                    formula,
                    &parsed[formula],
                    "formula",
                    "Formula",
                    node_id,
                    &valid_identifiers,
                )?;
            }
            if let Some(where_clause) = &node_spec.where_text {
                validate_known_identifiers(
                    where_clause,
                    &parsed[where_clause],
                    "where clause",
                    "Where clause",
                    node_id,
                    &valid_identifiers,
                )?;
            }
        }
        Ok(())
    }

    /// Get dependencies for a node.
    ///
    /// # Arguments
    /// * `node_id` - Node identifier to inspect
    ///
    /// # Returns
    /// Either an [`IndexSet`] of upstream dependencies or `None` if the node
    /// does not exist.
    pub fn get_dependencies(&self, node_id: &str) -> Option<&IndexSet<NodeId>> {
        self.dependencies.get(node_id)
    }

    /// Check for circular dependencies.
    ///
    /// Performs a depth-first search to surface a representative cycle when one
    /// exists. The `visited` set is shared across every starting node so a
    /// fully-explored subgraph is never re-walked, keeping the whole scan
    /// `O(V + E)` rather than `O(V * (V + E))`.
    ///
    /// # Errors
    ///
    /// Returns a circular-dependency error containing one representative cycle
    /// when same-period dependencies form a loop. Temporal `lag` and `shift`
    /// links are not graph edges and therefore do not cause this error.
    pub(crate) fn detect_cycles(&self) -> Result<()> {
        let mut visited: IndexSet<NodeId> = IndexSet::new();
        for node_id in self.dependencies.keys() {
            if let Some(cycle) = self.dfs_cycle(node_id.as_str(), &mut visited) {
                return Err(Error::CircularDependency(cycle));
            }
        }
        Ok(())
    }

    /// Walk one node's subgraph, returning a representative cycle if found.
    ///
    /// The traversal is iterative with an explicit stack. A recursive walk goes
    /// `V` frames deep on a chain of dependencies, and the graph comes from a
    /// user-supplied model (JSON), so a deep chain overflows the stack — an
    /// abort (SIGABRT) that the Python / WASM bindings cannot catch, not a
    /// recoverable error. Whether it overflows depends on node *order*: the
    /// shared `visited` set short-circuits a chain entered from its root, but a
    /// chain entered from its deep end recurses its full length, and node order
    /// in a JSON document is arbitrary.
    ///
    /// `on_path` mirrors `path` as a set so the cycle test is O(1) rather than
    /// a linear scan of the path on every step (the scan made a deep walk
    /// O(V²)). `path` is kept only to reconstruct the cycle for the diagnostic,
    /// which happens at most once.
    fn dfs_cycle(&self, start: &str, visited: &mut IndexSet<NodeId>) -> Option<Vec<String>> {
        if visited.contains(start) {
            return None;
        }

        // Each frame is (node, index of the next dependency to visit).
        let mut stack: Vec<(NodeId, usize)> = vec![(NodeId::new(start), 0)];
        let mut path: Vec<NodeId> = vec![NodeId::new(start)];
        let mut on_path: IndexSet<NodeId> = IndexSet::new();
        on_path.insert(NodeId::new(start));

        while let Some((node, dep_idx)) = stack.last().map(|(n, i)| (n.clone(), *i)) {
            let next_dep = self
                .dependencies
                .get(node.as_str())
                .and_then(|deps| deps.get_index(dep_idx))
                .cloned();

            match next_dep {
                Some(dep) => {
                    if let Some(frame) = stack.last_mut() {
                        frame.1 += 1;
                    }

                    if on_path.contains(&dep) {
                        // Back edge into the active path: report it from the
                        // point the path first reached `dep`.
                        let cycle_start = path.iter().position(|n| *n == dep).unwrap_or(0);
                        let mut cycle: Vec<String> = path
                            .get(cycle_start..)
                            .unwrap_or_default()
                            .iter()
                            .map(|n| n.as_str().to_string())
                            .collect();
                        cycle.push(dep.as_str().to_string());
                        return Some(cycle);
                    }

                    if !visited.contains(&dep) {
                        stack.push((dep.clone(), 0));
                        path.push(dep.clone());
                        on_path.insert(dep);
                    }
                }
                None => {
                    // Every dependency explored: this node is fully done.
                    if let Some((done, _)) = stack.pop() {
                        path.pop();
                        on_path.shift_remove(&done);
                        visited.insert(done);
                    }
                }
            }
        }

        None
    }
}

fn add_dependency_edges(
    node_id: &NodeId,
    node_deps: &IndexSet<NodeId>,
    dependencies: &mut IndexMap<NodeId, IndexSet<NodeId>>,
    dependents: &mut IndexMap<NodeId, IndexSet<NodeId>>,
) {
    for dep in node_deps {
        if let Some(deps) = dependencies.get_mut(node_id) {
            deps.insert(dep.clone());
        }
        if let Some(dep_set) = dependents.get_mut(dep) {
            dep_set.insert(node_id.clone());
        }
    }
}

/// Compute the topological evaluation order.
///
/// Nodes are returned in an order where all dependencies appear before the
/// nodes that depend on them. The function returns an error if a cycle is
/// present.
///
/// # Arguments
/// * `graph` - Dependency graph built from a [`FinancialModelSpec`](crate::types::FinancialModelSpec)
///
/// The order is deterministic for a fixed graph and is suitable for one
/// period's evaluation. It does not imply an ordering between historical
/// references, because those are intentionally excluded from direct edges.
///
/// # Errors
///
/// Returns an evaluation error if the graph contains a same-period cycle. The
/// diagnostic lists the nodes that remain unprocessed so callers can locate
/// the circular dependency.
pub(crate) fn evaluate_order(graph: &DependencyGraph) -> Result<Vec<NodeId>> {
    crate::utils::graph::toposort_ids(&graph.dependencies).map_err(|unprocessed| {
        Error::eval(format!(
            "Circular dependency detected in model. Affected nodes: {}",
            unprocessed
                .iter()
                .map(|id| id.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ))
    })
}

/// Extract node dependencies from a formula string.
///
/// Uses shared formula utilities to find standalone identifier references.
/// This specifically uses `extract_direct_dependencies` which parses the AST
/// and ignores references inside `lag()` and `shift()` calls, allowing for
/// temporal cycles (like corkscrews) without blocking the DAG.
fn extract_dependencies(
    ast: &crate::dsl::ast::StmtExpr,
    all_node_ids: &IndexSet<NodeId>,
) -> IndexSet<NodeId> {
    crate::utils::formula::extract_direct_dependencies(ast)
        .into_iter()
        .filter(|id| all_node_ids.contains(id.as_str()))
        .collect()
}

/// Unicode-scalar Levenshtein distance via two-row dynamic programming.
fn levenshtein(a: &str, b: &str) -> usize {
    if a == b {
        return 0;
    }
    let b_chars: Vec<char> = b.chars().collect();
    let m = b_chars.len();
    let mut prev: Vec<usize> = (0..=m).collect();
    let mut curr = vec![0; m + 1];
    for (i, ca) in a.chars().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in b_chars.iter().enumerate() {
            let cost = usize::from(ca != cb);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[m]
}

fn validate_known_identifiers(
    source: &str,
    ast: &crate::dsl::ast::StmtExpr,
    location: &str,
    label: &str,
    node_id: &NodeId,
    valid_identifiers: &IndexSet<NodeId>,
) -> Result<()> {
    let mut identifiers = IndexSet::new();
    crate::utils::formula::collect_identifiers_from_ast(ast, &mut identifiers, false);
    for identifier in identifiers {
        if identifier.starts_with("cs.") {
            continue;
        }
        if !valid_identifiers.contains(identifier.as_str()) {
            return Err(Error::eval(format!(
                "Unknown identifier '{identifier}' in {location} for node '{node_id}'. \
                 {label}: '{source}'. \
                 This identifier does not exist in the model. \
                 Did you mean one of: {}?",
                suggest_similar_identifiers(&identifier, valid_identifiers)
            )));
        }
    }
    Ok(())
}

/// Suggest similar identifiers for a typo using Levenshtein distance.
///
/// Returns a comma-separated list of up to 3 most similar identifiers.
fn suggest_similar_identifiers(typo: &str, valid: &IndexSet<NodeId>) -> String {
    let mut similarities: Vec<(usize, &NodeId)> = valid
        .iter()
        .map(|id| (levenshtein(typo, id.as_str()), id))
        .collect();
    similarities.sort_by_key(|(dist, _)| *dist);
    similarities
        .iter()
        .take(3)
        .map(|(_, id)| id.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builder::ModelBuilder;

    #[test]
    fn test_simple_dag() {
        let model = {
            let mut model_builder_1 = ModelBuilder::new("test");
            model_builder_1.periods("2025Q1..Q2", None).unwrap();
            model_builder_1.compute("a", "10").unwrap();
            model_builder_1.compute("b", "a * 2").unwrap();
            model_builder_1.compute("c", "b + a").unwrap();
            model_builder_1.build().unwrap()
        };

        let graph = DependencyGraph::from_model(&model).unwrap();

        assert_eq!(graph.dependencies["a"].len(), 0);
        assert!(graph.dependencies["b"].contains("a"));
        assert!(graph.dependencies["c"].contains("b"));
        assert!(graph.dependencies["c"].contains("a"));
    }

    #[test]
    fn test_topological_sort() {
        let model = {
            let mut model_builder_1 = ModelBuilder::new("test");
            model_builder_1.periods("2025Q1..Q2", None).unwrap();
            model_builder_1.compute("a", "10").unwrap();
            model_builder_1.compute("b", "a * 2").unwrap();
            model_builder_1.compute("c", "b + a").unwrap();
            model_builder_1.build().unwrap()
        };

        let graph = DependencyGraph::from_model(&model).unwrap();
        let order = evaluate_order(&graph).unwrap();

        let a_pos = order.iter().position(|n| n == "a").unwrap();
        let b_pos = order.iter().position(|n| n == "b").unwrap();
        let c_pos = order.iter().position(|n| n == "c").unwrap();

        assert!(a_pos < b_pos);
        assert!(b_pos < c_pos);
    }

    #[test]
    fn test_cycle_detection() {
        // Cycles are now caught at build time by ModelBuilder::build()
        let result = {
            let mut model_builder_1 = ModelBuilder::new("test");
            model_builder_1.periods("2025Q1..Q2", None).unwrap();
            model_builder_1.compute("a", "b + 1").unwrap();
            model_builder_1.compute("b", "c + 1").unwrap();
            model_builder_1.compute("c", "a + 1").unwrap();
            model_builder_1.build()
        };

        assert!(result.is_err());
        let err = result.unwrap_err().to_string();
        assert!(
            err.contains("Circular dependency"),
            "expected circular dependency error, got: {err}"
        );
    }

    /// Build a chain `a0 <- a1 <- ... <- a{n-1}`, inserted deepest-first.
    ///
    /// Insertion order matters: the shared `visited` set short-circuits a chain
    /// entered from its root, so only a deep-end entry exercises full-length
    /// traversal. Node order in a JSON model is arbitrary, so this order is
    /// just as reachable as any other.
    fn deep_chain_model(n: usize) -> crate::types::FinancialModelSpec {
        use crate::types::{FinancialModelSpec, NodeSpec, NodeType};
        let periods = finstack_quant_core::dates::build_periods("2025Q1..Q1", None)
            .expect("periods")
            .into_periods();
        let mut model = FinancialModelSpec::new(
            "deep",
            finstack_quant_core::dates::PeriodPlan::new(
                finstack_quant_core::dates::PeriodCalendar::Gregorian,
                periods,
            )
            .expect("valid period plan"),
        );
        for i in (1..n).rev() {
            {
                let node = NodeSpec::new(format!("a{i}"), NodeType::Mixed)
                    .with_formula(format!("a{} + 1", i - 1));
                model.nodes.insert(node.node_id.clone(), node)
            };
        }
        model.nodes.insert(
            "a0".into(),
            NodeSpec::new("a0", NodeType::Mixed).with_formula("1"),
        );
        model
    }

    /// Cycle detection must not overflow the stack on a deep dependency chain.
    ///
    /// The walk used to recurse once per node, so a 20k chain entered from its
    /// deep end aborted the process (SIGABRT) — uncatchable by the bindings,
    /// and reachable from a model spec supplied as JSON.
    #[test]
    fn deep_dependency_chain_does_not_overflow_the_stack() {
        let model = deep_chain_model(20_000);
        let graph = DependencyGraph::from_model(&model).expect("graph builds");
        graph
            .detect_cycles()
            .expect("a 20k-node chain is acyclic and must not abort");
    }

    /// The iterative walk must still find a cycle, and report it.
    #[test]
    fn deep_chain_with_a_cycle_is_still_detected() {
        use crate::types::{NodeSpec, NodeType};
        let mut model = deep_chain_model(2_000);
        // Close the loop: a0 now depends on the far end of the chain.
        model.nodes.insert(
            "a0".into(),
            NodeSpec::new("a0", NodeType::Mixed).with_formula("a1999 + 1"),
        );

        let graph = DependencyGraph::from_model(&model).expect("graph builds");
        let err = graph
            .detect_cycles()
            .expect_err("a closed loop must be reported");
        assert!(
            err.to_string().contains("Circular dependency"),
            "expected a circular-dependency diagnostic, got: {err}"
        );
    }

    #[test]
    fn test_extract_dependencies() {
        let all_nodes: IndexSet<NodeId> = ["revenue", "cogs", "gross_profit"]
            .iter()
            .map(|s| NodeId::new(*s))
            .collect();

        let deps = extract_dependencies(
            &crate::dsl::parse_formula("revenue - cogs").unwrap(),
            &all_nodes,
        );
        assert_eq!(deps.len(), 2);
        assert!(deps.contains("revenue"));
        assert!(deps.contains("cogs"));
    }

    #[test]
    fn test_lag_breaks_cycle() {
        let model = {
            let mut model_builder_1 = ModelBuilder::new("test");
            model_builder_1.periods("2025Q1..Q2", None).unwrap();
            model_builder_1.compute("a", "lag(b, 1)").unwrap(); // lagged dependency
            model_builder_1.compute("b", "a + 1").unwrap(); // direct dependency
            model_builder_1.build().unwrap()
        };

        let graph = DependencyGraph::from_model(&model).unwrap();

        // Should NOT detect cycle because a's dependency on b is lagged
        let result = graph.detect_cycles();
        assert!(result.is_ok());

        // Order should be a then b (since b depends on a, and a depends on nothing in current period)
        let order = evaluate_order(&graph).unwrap();
        let a_pos = order
            .iter()
            .position(|n| n == "a")
            .expect("node a should exist");
        let b_pos = order
            .iter()
            .position(|n| n == "b")
            .expect("node b should exist");
        assert!(a_pos < b_pos);
    }

    #[test]
    fn test_levenshtein_distance() {
        assert_eq!(levenshtein("", ""), 0);
        assert_eq!(levenshtein("abc", "abc"), 0);
        assert_eq!(levenshtein("abc", ""), 3);
        assert_eq!(levenshtein("", "abc"), 3);
        assert_eq!(levenshtein("kitten", "sitting"), 3);
        assert_eq!(levenshtein("revenue", "revnue"), 1);
    }

    #[test]
    fn test_levenshtein_stress() {
        let long_a: String = "a".repeat(200);
        let long_b: String = "b".repeat(200);
        let dist = levenshtein(&long_a, &long_b);
        assert_eq!(dist, 200);

        let same: String = "x".repeat(200);
        assert_eq!(levenshtein(&same, &same), 0);
    }

    #[test]
    fn test_where_clause_adds_dependencies() {
        let model = {
            let mut model_builder_1 = ModelBuilder::new("test");
            model_builder_1.periods("2025Q1..Q2", None).unwrap();
            model_builder_1.value_scalar("revenue", &[]);
            let mut model_builder_1 = model_builder_1.mixed("margin");
            model_builder_1.formula("1.0").unwrap();
            let mut model_builder_1 = model_builder_1.build().unwrap();
            model_builder_1
                .where_clause("margin", "revenue > 0.0")
                .unwrap();
            model_builder_1.build().unwrap()
        };

        let graph = DependencyGraph::from_model(&model).unwrap();
        assert!(graph.dependencies["margin"].contains("revenue"));
        assert!(graph.dependents["revenue"].contains("margin"));
    }
}
