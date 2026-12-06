//! Flat, deduplicated, register-allocated execution plans for the scalar expression evaluator.

use super::ast::*;
use crate::FxHashMap;
use smallvec::SmallVec;

/// Sentinel `out_slot` indicating the instruction writes directly to the returned `Vec<f64>`.
pub(crate) const ROOT_SLOT: u32 = u32::MAX;

/// Input operand reference for an executable instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OperandRef {
    /// Zero-copy read from input column `col_idx` (index into `ExecutionPlan::columns`).
    Column(u32),
    /// Constant finite `f64` stored as raw IEEE-754 bits (preserves signed zero).
    Literal(u64),
    /// Read from reusable arena slot `slot_idx` (`0..ExecutionPlan::num_slots`).
    Slot(u32),
}

/// Concrete scalar operation for an executable instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExecKind {
    /// Binary arithmetic, comparison, or Kleene logical operator.
    BinOp {
        op: BinOp,
        left: OperandRef,
        right: OperandRef,
    },
    /// Unary negation or Kleene logical NOT.
    UnaryOp { op: UnaryOp, operand: OperandRef },
    /// Elementwise ternary conditional.
    IfThenElse {
        cond: OperandRef,
        then_val: OperandRef,
        else_val: OperandRef,
    },
    /// Unary elementwise function (`Abs`, `Sign`, `Floor`, `Ceil`, `Ln`, `Exp`, `Log10`, `Sqrt`, `IsMissing`).
    UnaryFn { func: Function, arg: OperandRef },
    /// Binary exponentiation `pow(base, exp)`.
    Pow { base: OperandRef, exp: OperandRef },
    /// Decimal quantization `round(arg, digits)` with compile-time validated `i32` digits.
    Round { arg: OperandRef, digits: i32 },
    /// Inclusive bounded clamp `clamp(arg, lo, hi)`.
    Clamp {
        arg: OperandRef,
        lo: OperandRef,
        hi: OperandRef,
    },
}

/// One executable instruction in topological order.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ExecOp {
    /// Original dense post-order DAG node ID (for exact `Error::ExpressionEvaluation::node`).
    pub node_id: u32,
    /// Destination arena slot (`0..num_slots`), or `ROOT_SLOT` for the final root op.
    pub out_slot: u32,
    /// Operation and resolved input operands.
    pub kind: ExecKind,
}

/// How the root value of an execution plan is produced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RootSource {
    /// Expression is a bare column reference (index into `ExecutionPlan::columns`).
    Column(u32),
    /// Expression is a bare finite literal (raw IEEE-754 `f64` bits).
    Literal(u64),
    /// Expression is computed by the final instruction in `ExecutionPlan::ops`.
    Computed,
}

const MAX_DAG_RECURSION_DEPTH: usize = 512;

/// Flat, deduplicated, register-allocated execution plan.
#[derive(Debug, Clone)]
pub(crate) struct ExecutionPlan {
    /// Unique column names in exact first-appearance DAG order.
    pub columns: Vec<Box<str>>,
    /// Computed instructions in topological order; final instruction has `out_slot == ROOT_SLOT`.
    pub ops: Vec<ExecOp>,
    /// Number of reusable arena slots required during evaluation.
    pub num_slots: usize,
    /// How the root result is produced.
    pub root: RootSource,
    /// Total number of unique DAG nodes (including columns and literals), for tracing/diagnostics.
    pub total_nodes: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum InteriorOp {
    Call(Function),
    BinOp(BinOp),
    UnaryOp(UnaryOp),
    IfThenElse,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct OpKey {
    op: InteriorOp,
    deps: [u32; 3],
    len: u8,
}

enum Frame<'a> {
    Visit(&'a Expr, usize),
    Finish(InteriorOp, u8),
}

#[derive(Clone, Copy)]
enum NodeBinding {
    Column(u32),
    Literal(u64),
    /// Index into `ops`.
    Op(u32),
}

fn allocation_error(error: std::collections::TryReserveError) -> crate::Error {
    crate::Error::Validation(format!(
        "could not allocate scalar expression plan: {error}"
    ))
}

fn smallvec_alloc_error(error: smallvec::CollectionAllocErr) -> crate::Error {
    crate::Error::Validation(format!(
        "could not allocate scalar expression plan: {error}"
    ))
}

fn validate_call(function: Function, children: &[Expr]) -> crate::Result<InteriorOp> {
    if !function.is_scalar_evaluable() {
        return Err(crate::Error::Validation(format!(
            "Expression function '{function}' is a statements-layer function"
        )));
    }
    let arity = match function {
        Function::Pow => 2..=2,
        Function::Clamp => 3..=3,
        Function::Round => 1..=2,
        _ => 1..=1,
    };
    if !arity.contains(&children.len()) {
        return Err(crate::Error::Validation(format!(
            "{function} received {} arguments, expected {arity:?}",
            children.len()
        )));
    }
    if function == Function::Round && children.len() == 2 {
        match children[1].node {
            ExprNode::Literal(d)
                if (i32::MIN as f64..=i32::MAX as f64).contains(&d) && d.fract() == 0.0 => {}
            _ => {
                return Err(crate::Error::Validation(
                    "round digits must be a direct integer literal in the i32 range".into(),
                ));
            }
        }
    }
    Ok(InteriorOp::Call(function))
}

/// Drain an owned tree iteratively on both successful compilation and rejection.
pub(crate) fn build_plan(expr: Expr) -> crate::Result<ExecutionPlan> {
    let result = build_borrowed_plan(&expr);
    discard_tree(expr);
    result
}

#[inline]
fn bind_operand(
    dep_dag_id: u32,
    bindings: &[NodeBinding],
    last_use: &mut [u32],
    consumer_op_idx: u32,
) -> OperandRef {
    match bindings[dep_dag_id as usize] {
        NodeBinding::Column(col_idx) => OperandRef::Column(col_idx),
        NodeBinding::Literal(bits) => OperandRef::Literal(bits),
        NodeBinding::Op(dep_op_idx) => {
            last_use[dep_op_idx as usize] = consumer_op_idx;
            OperandRef::Slot(dep_op_idx)
        }
    }
}

fn collect_dead_deps(kind: ExecKind, last_use: &[u32], op_idx: u32) -> ([u32; 3], usize) {
    let mut dead = [0_u32; 3];
    let mut len = 0_usize;
    let mut consider = |operand: OperandRef| {
        if let OperandRef::Slot(dep_op_idx) = operand
            && last_use[dep_op_idx as usize] == op_idx
            && !dead[..len].contains(&dep_op_idx)
        {
            dead[len] = dep_op_idx;
            len += 1;
        }
    };
    match kind {
        ExecKind::BinOp { left, right, .. } => {
            consider(left);
            consider(right);
        }
        ExecKind::UnaryOp { operand, .. }
        | ExecKind::UnaryFn { arg: operand, .. }
        | ExecKind::Round { arg: operand, .. } => {
            consider(operand);
        }
        ExecKind::IfThenElse {
            cond,
            then_val,
            else_val,
        } => {
            consider(cond);
            consider(then_val);
            consider(else_val);
        }
        ExecKind::Pow { base, exp } => {
            consider(base);
            consider(exp);
        }
        ExecKind::Clamp { arg, lo, hi } => {
            consider(arg);
            consider(lo);
            consider(hi);
        }
    }
    (dead, len)
}

#[inline]
fn remap_operand(operand: &mut OperandRef, op_slot: &[u32]) {
    if let OperandRef::Slot(dep_op_idx) = operand {
        *dep_op_idx = op_slot[*dep_op_idx as usize];
    }
}

fn remap_kind(kind: &mut ExecKind, op_slot: &[u32]) {
    match kind {
        ExecKind::BinOp { left, right, .. } => {
            remap_operand(left, op_slot);
            remap_operand(right, op_slot);
        }
        ExecKind::UnaryOp { operand, .. }
        | ExecKind::UnaryFn { arg: operand, .. }
        | ExecKind::Round { arg: operand, .. } => {
            remap_operand(operand, op_slot);
        }
        ExecKind::IfThenElse {
            cond,
            then_val,
            else_val,
        } => {
            remap_operand(cond, op_slot);
            remap_operand(then_val, op_slot);
            remap_operand(else_val, op_slot);
        }
        ExecKind::Pow { base, exp } => {
            remap_operand(base, op_slot);
            remap_operand(exp, op_slot);
        }
        ExecKind::Clamp { arg, lo, hi } => {
            remap_operand(arg, op_slot);
            remap_operand(lo, op_slot);
            remap_operand(hi, op_slot);
        }
    }
}

/// Linear-scan liveness slot allocator over topologically ordered `ops`.
///
/// Guarantees `out_slot != input_slot` on every instruction by allocating the
/// destination slot before freeing dead input slots, enabling disjoint slice
/// borrowing without `unsafe`.
fn assign_slots(ops: &mut [ExecOp], last_use: &[u32]) -> crate::Result<usize> {
    let mut op_slot: SmallVec<[u32; 64]> = SmallVec::new();
    let mut free_slots: SmallVec<[u32; 16]> = SmallVec::new();
    let mut num_slots: u32 = 0;
    let last_op = ops.len().saturating_sub(1);

    for (op_idx, op) in ops.iter_mut().enumerate() {
        let (dead_deps, dead_len) = collect_dead_deps(op.kind, last_use, op_idx as u32);
        remap_kind(&mut op.kind, &op_slot);

        if op_idx == last_op {
            op.out_slot = ROOT_SLOT;
        } else {
            let slot = free_slots.pop().unwrap_or_else(|| {
                let s = num_slots;
                num_slots += 1;
                s
            });
            op_slot.try_reserve(1).map_err(smallvec_alloc_error)?;
            op_slot.push(slot);
            op.out_slot = slot;
        }

        for &dep_op_idx in &dead_deps[..dead_len] {
            free_slots.try_reserve(1).map_err(smallvec_alloc_error)?;
            free_slots.push(op_slot[dep_op_idx as usize]);
        }
    }

    debug_assert_eq!(free_slots.len(), num_slots as usize);
    Ok(num_slots as usize)
}

/// Compile a borrowed AST without recursively cloning it.
pub(crate) fn build_borrowed_plan(expr: &Expr) -> crate::Result<ExecutionPlan> {
    let mut pending: SmallVec<[Frame<'_>; 64]> = SmallVec::new();
    pending.push(Frame::Visit(expr, 0));
    let mut results: SmallVec<[u32; 64]> = SmallVec::new();
    let mut bindings: SmallVec<[NodeBinding; 64]> = SmallVec::new();
    let mut last_use: SmallVec<[u32; 64]> = SmallVec::new();

    let mut columns: Vec<Box<str>> = Vec::new();
    let mut ops: Vec<ExecOp> = Vec::new();

    let mut columns_map: FxHashMap<&str, u32> = FxHashMap::default();
    let mut literals_map: FxHashMap<u64, u32> = FxHashMap::default();
    let mut ops_map: FxHashMap<OpKey, u32> = FxHashMap::default();
    let mut visited = 0usize;

    while let Some(frame) = pending.pop() {
        match frame {
            Frame::Visit(expr, depth) => {
                visited += 1;
                if visited > 100_000 {
                    return Err(crate::Error::Validation(
                        "expression exceeds 100,000 syntax nodes".into(),
                    ));
                }
                if depth >= MAX_DAG_RECURSION_DEPTH {
                    return Err(crate::Error::Validation(format!(
                        "Execution plan exceeded maximum DAG recursion depth of {MAX_DAG_RECURSION_DEPTH}"
                    )));
                }
                match &expr.node {
                    ExprNode::Column(name) => {
                        columns_map.try_reserve(1).map_err(allocation_error)?;
                        let dag_id = match columns_map.entry(name.as_str()) {
                            std::collections::hash_map::Entry::Occupied(entry) => *entry.get(),
                            std::collections::hash_map::Entry::Vacant(slot) => {
                                let col_idx = columns.len() as u32;
                                columns.try_reserve(1).map_err(allocation_error)?;
                                columns.push(name.as_str().into());
                                let dag_id = bindings.len() as u32;
                                bindings.try_reserve(1).map_err(smallvec_alloc_error)?;
                                bindings.push(NodeBinding::Column(col_idx));
                                slot.insert(dag_id);
                                dag_id
                            }
                        };
                        results.try_reserve(1).map_err(smallvec_alloc_error)?;
                        results.push(dag_id);
                    }
                    ExprNode::Literal(value) if value.is_finite() => {
                        let bits = value.to_bits();
                        literals_map.try_reserve(1).map_err(allocation_error)?;
                        let dag_id = match literals_map.entry(bits) {
                            std::collections::hash_map::Entry::Occupied(entry) => *entry.get(),
                            std::collections::hash_map::Entry::Vacant(slot) => {
                                let dag_id = bindings.len() as u32;
                                bindings.try_reserve(1).map_err(smallvec_alloc_error)?;
                                bindings.push(NodeBinding::Literal(bits));
                                slot.insert(dag_id);
                                dag_id
                            }
                        };
                        results.try_reserve(1).map_err(smallvec_alloc_error)?;
                        results.push(dag_id);
                    }
                    ExprNode::Literal(_) => {
                        return Err(crate::Error::Validation(
                            "scalar expression literal must be finite".into(),
                        ));
                    }
                    ExprNode::Call(function, children) => {
                        let interior_op = validate_call(*function, children)?;
                        let child_count = children.len();
                        pending
                            .try_reserve(1 + child_count)
                            .map_err(smallvec_alloc_error)?;
                        pending.push(Frame::Finish(interior_op, child_count as u8));
                        for child in children.iter().rev() {
                            pending.push(Frame::Visit(child, depth + 1));
                        }
                    }
                    ExprNode::BinOp { op, left, right } => {
                        pending.try_reserve(3).map_err(smallvec_alloc_error)?;
                        pending.push(Frame::Finish(InteriorOp::BinOp(*op), 2));
                        pending.push(Frame::Visit(right.as_ref(), depth + 1));
                        pending.push(Frame::Visit(left.as_ref(), depth + 1));
                    }
                    ExprNode::UnaryOp { op, operand } => {
                        pending.try_reserve(2).map_err(smallvec_alloc_error)?;
                        pending.push(Frame::Finish(InteriorOp::UnaryOp(*op), 1));
                        pending.push(Frame::Visit(operand.as_ref(), depth + 1));
                    }
                    ExprNode::IfThenElse {
                        condition,
                        then_expr,
                        else_expr,
                    } => {
                        pending.try_reserve(4).map_err(smallvec_alloc_error)?;
                        pending.push(Frame::Finish(InteriorOp::IfThenElse, 3));
                        pending.push(Frame::Visit(else_expr.as_ref(), depth + 1));
                        pending.push(Frame::Visit(then_expr.as_ref(), depth + 1));
                        pending.push(Frame::Visit(condition.as_ref(), depth + 1));
                    }
                    ExprNode::MoneyLiteral(_) => {
                        return Err(crate::Error::Validation(
                            "money literals require the typed statements evaluator".into(),
                        ));
                    }
                    ExprNode::CsRef { .. } => {
                        return Err(crate::Error::Validation(
                            "capital-structure references require the statements evaluator".into(),
                        ));
                    }
                }
            }
            Frame::Finish(interior_op, child_count) => {
                let len = usize::from(child_count);
                let start = results.len() - len;
                let mut deps = [0_u32; 3];
                deps[..len].copy_from_slice(&results[start..]);
                results.truncate(start);

                let key = OpKey {
                    op: interior_op,
                    deps,
                    len: child_count,
                };
                ops_map.try_reserve(1).map_err(allocation_error)?;
                let dag_id = match ops_map.entry(key) {
                    std::collections::hash_map::Entry::Occupied(entry) => *entry.get(),
                    std::collections::hash_map::Entry::Vacant(slot) => {
                        let dag_id = bindings.len() as u32;
                        let op_idx = ops.len() as u32;
                        let kind = match interior_op {
                            InteriorOp::BinOp(op) => {
                                let left = bind_operand(deps[0], &bindings, &mut last_use, op_idx);
                                let right = bind_operand(deps[1], &bindings, &mut last_use, op_idx);
                                ExecKind::BinOp { op, left, right }
                            }
                            InteriorOp::UnaryOp(op) => {
                                let operand =
                                    bind_operand(deps[0], &bindings, &mut last_use, op_idx);
                                ExecKind::UnaryOp { op, operand }
                            }
                            InteriorOp::IfThenElse => {
                                let cond = bind_operand(deps[0], &bindings, &mut last_use, op_idx);
                                let then_val =
                                    bind_operand(deps[1], &bindings, &mut last_use, op_idx);
                                let else_val =
                                    bind_operand(deps[2], &bindings, &mut last_use, op_idx);
                                ExecKind::IfThenElse {
                                    cond,
                                    then_val,
                                    else_val,
                                }
                            }
                            InteriorOp::Call(Function::Pow) => {
                                let base = bind_operand(deps[0], &bindings, &mut last_use, op_idx);
                                let exp = bind_operand(deps[1], &bindings, &mut last_use, op_idx);
                                ExecKind::Pow { base, exp }
                            }
                            InteriorOp::Call(Function::Clamp) => {
                                let arg = bind_operand(deps[0], &bindings, &mut last_use, op_idx);
                                let lo = bind_operand(deps[1], &bindings, &mut last_use, op_idx);
                                let hi = bind_operand(deps[2], &bindings, &mut last_use, op_idx);
                                ExecKind::Clamp { arg, lo, hi }
                            }
                            InteriorOp::Call(Function::Round) => {
                                let arg = bind_operand(deps[0], &bindings, &mut last_use, op_idx);
                                let digits = if child_count == 1 {
                                    0
                                } else if let NodeBinding::Literal(bits) =
                                    bindings[deps[1] as usize]
                                {
                                    f64::from_bits(bits) as i32
                                } else {
                                    return Err(crate::Error::Validation(
                                        "round digits must be a direct integer literal in the i32 range"
                                            .into(),
                                    ));
                                };
                                ExecKind::Round { arg, digits }
                            }
                            InteriorOp::Call(func) => {
                                let arg = bind_operand(deps[0], &bindings, &mut last_use, op_idx);
                                ExecKind::UnaryFn { func, arg }
                            }
                        };
                        ops.try_reserve(1).map_err(allocation_error)?;
                        ops.push(ExecOp {
                            node_id: dag_id,
                            out_slot: ROOT_SLOT,
                            kind,
                        });
                        last_use.try_reserve(1).map_err(smallvec_alloc_error)?;
                        last_use.push(0);
                        bindings.try_reserve(1).map_err(smallvec_alloc_error)?;
                        bindings.push(NodeBinding::Op(op_idx));
                        slot.insert(dag_id);
                        dag_id
                    }
                };
                results.try_reserve(1).map_err(smallvec_alloc_error)?;
                results.push(dag_id);
            }
        }
    }

    let Some(&root_dag_id) = results.first() else {
        return Err(crate::Error::Internal(
            "expression planner produced no root node".into(),
        ));
    };
    let total_nodes = bindings.len();
    let root = match bindings[root_dag_id as usize] {
        NodeBinding::Column(col_idx) => RootSource::Column(col_idx),
        NodeBinding::Literal(bits) => RootSource::Literal(bits),
        NodeBinding::Op(_) => RootSource::Computed,
    };

    let num_slots = if ops.is_empty() {
        0
    } else {
        assign_slots(&mut ops, &last_use)?
    };

    Ok(ExecutionPlan {
        columns,
        ops,
        num_slots,
        root,
        total_nodes,
    })
}

/// Drain rejected owned trees without recursive `Expr` destruction.
fn discard_tree(expr: Expr) {
    let mut pending: SmallVec<[Expr; 8]> = SmallVec::new();
    pending.push(expr);
    while let Some(expr) = pending.pop() {
        match expr.node {
            ExprNode::Call(_, args) => pending.extend(args),
            ExprNode::BinOp { left, right, .. } => {
                pending.push(*left);
                pending.push(*right);
            }
            ExprNode::UnaryOp { operand, .. } => pending.push(*operand),
            ExprNode::IfThenElse {
                condition,
                then_expr,
                else_expr,
            } => {
                pending.push(*condition);
                pending.push(*then_expr);
                pending.push(*else_expr);
            }
            ExprNode::Column(_)
            | ExprNode::Literal(_)
            | ExprNode::MoneyLiteral(_)
            | ExprNode::CsRef { .. } => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dag_builder_deduplicates_structurally_identical_nodes() {
        let a = Expr::call(Function::Pow, vec![Expr::column("x"), Expr::literal(3.0)]);
        let b = Expr::call(Function::Pow, vec![Expr::column("x"), Expr::literal(3.0)]);

        let plan = build_plan(Expr::bin_op(BinOp::Add, a, b))
            .expect("valid expressions should build a DAG plan");
        assert_eq!(plan.total_nodes, 4, "column, literal, pow, add");
        assert_eq!(plan.ops.len(), 2, "pow, add");
        assert_eq!(plan.columns.len(), 1);
        assert_eq!(plan.root, RootSource::Computed);
        assert_eq!(plan.ops.last().map(|op| op.out_slot), Some(ROOT_SLOT));
    }

    #[test]
    fn dag_builder_orders_dependencies_topologically() {
        let col = Expr::column("x");
        let lit = Expr::literal(2.0);
        let pow = Expr::call(Function::Pow, vec![col.clone(), lit.clone()]);
        let round = Expr::call(Function::Round, vec![col, lit]);

        let plan = build_plan(Expr::bin_op(BinOp::Mul, pow, round))
            .expect("valid expressions should build a DAG plan");
        assert_eq!(plan.total_nodes, 5);
        assert_eq!(plan.ops.len(), 3, "pow, round, mul");
        assert_eq!(plan.num_slots, 2);

        for window in plan.ops.windows(2) {
            assert!(window[0].node_id < window[1].node_id);
        }
    }

    #[test]
    fn public_compilation_rejects_deep_trees_on_a_small_stack() {
        std::thread::Builder::new()
            .stack_size(64 * 1024)
            .spawn(|| {
                for unsupported_root in [false, true] {
                    let mut expr = Expr::column("x");
                    for _ in 0..100_000 {
                        expr = Expr::unary_op(UnaryOp::Neg, expr);
                    }
                    if unsupported_root {
                        expr = Expr::call(Function::Lag, vec![expr]);
                    }
                    let error = crate::expr::CompiledExpr::new(expr).expect_err("must reject");
                    let expected = if unsupported_root {
                        "statements-layer"
                    } else {
                        "maximum DAG recursion depth"
                    };
                    assert!(error.to_string().contains(expected), "{error}");
                }
            })
            .expect("spawn small-stack test")
            .join()
            .expect("compilation and error cleanup must not overflow");
    }

    #[test]
    fn public_compilation_rejects_the_depth_limit() {
        let mut expr = Expr::column("x");
        for _ in 0..MAX_DAG_RECURSION_DEPTH {
            expr = Expr::unary_op(UnaryOp::Neg, expr);
        }
        assert!(crate::expr::CompiledExpr::new(expr).is_err());
    }

    #[test]
    fn literal_identity_preserves_signed_zero_and_rejects_nonfinite_numbers() {
        let plan = build_plan(Expr::bin_op(
            BinOp::Add,
            Expr::literal(0.0),
            Expr::literal(-0.0),
        ))
        .unwrap();
        assert_eq!(plan.total_nodes, 3);
        assert_eq!(plan.ops.len(), 1);
        assert_eq!(plan.num_slots, 0);
        for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(build_plan(Expr::literal(invalid)).is_err());
        }
    }

    #[test]
    fn dag_build_plan_accepts_ast_below_depth_limit() {
        let mut expr = Expr::column("x");
        for _ in 0..MAX_DAG_RECURSION_DEPTH - 1 {
            expr = Expr::unary_op(UnaryOp::Neg, expr);
        }

        let plan = build_plan(expr).expect("AST below the depth limit should build a plan");
        assert_eq!(plan.total_nodes, MAX_DAG_RECURSION_DEPTH);
        assert_eq!(plan.ops.len(), MAX_DAG_RECURSION_DEPTH - 1);
        assert!(plan.num_slots <= 2);
    }

    #[test]
    fn occurrence_limit_applies_before_subexpression_deduplication() {
        fn repeated(leaves: usize) -> Expr {
            if leaves == 1 {
                Expr::literal(1.0)
            } else {
                Expr::bin_op(
                    BinOp::Add,
                    repeated(leaves / 2),
                    repeated(leaves - leaves / 2),
                )
            }
        }
        // 50,000 leaves and 49,999 binary operators; the unary root makes 100,000.
        let admitted = Expr::unary_op(UnaryOp::Neg, repeated(50_000));
        assert!(build_borrowed_plan(&admitted).is_ok());
        let rejected = Expr::unary_op(UnaryOp::Neg, admitted);
        assert!(
            build_plan(rejected)
                .unwrap_err()
                .to_string()
                .contains("100,000")
        );
    }

    #[test]
    fn dag_builder_keeps_dependency_chain_in_topological_order() {
        let col_x = Expr::column("x");
        let abs_x = Expr::call(Function::Abs, vec![col_x]);
        let sqrt_abs = Expr::call(Function::Sqrt, vec![abs_x]);

        let plan = build_plan(sqrt_abs).expect("valid expressions should build a DAG plan");
        assert_eq!(plan.columns.as_slice(), &[Box::<str>::from("x")]);
        assert_eq!(plan.ops.len(), 2);
        assert!(matches!(
            plan.ops[0].kind,
            ExecKind::UnaryFn {
                func: Function::Abs,
                arg: OperandRef::Column(0),
            }
        ));
        assert!(matches!(
            plan.ops[1].kind,
            ExecKind::UnaryFn {
                func: Function::Sqrt,
                arg: OperandRef::Slot(0),
            }
        ));
    }

    #[test]
    fn liveness_slot_allocation_bounds_and_disjointness() {
        fn assert_disjoint(plan: &ExecutionPlan) {
            for op in &plan.ops {
                let check = |operand: OperandRef| {
                    if let OperandRef::Slot(s) = operand {
                        assert!(usize::try_from(s).unwrap() < plan.num_slots);
                        assert_ne!(s, op.out_slot, "input and output slots must be disjoint");
                    }
                };
                match op.kind {
                    ExecKind::BinOp { left, right, .. } => {
                        check(left);
                        check(right);
                    }
                    ExecKind::UnaryOp { operand, .. }
                    | ExecKind::UnaryFn { arg: operand, .. }
                    | ExecKind::Round { arg: operand, .. } => check(operand),
                    ExecKind::IfThenElse {
                        cond,
                        then_val,
                        else_val,
                    } => {
                        check(cond);
                        check(then_val);
                        check(else_val);
                    }
                    ExecKind::Pow { base, exp } => {
                        check(base);
                        check(exp);
                    }
                    ExecKind::Clamp { arg, lo, hi } => {
                        check(arg);
                        check(lo);
                        check(hi);
                    }
                }
            }
        }

        // 30-column arithmetic chain should use <= 3 slots.
        let mut chain = Expr::column("c0");
        for i in 1..30 {
            let term = Expr::bin_op(
                BinOp::Mul,
                Expr::column(format!("c{i}")),
                Expr::literal(1.0 + i as f64 * 0.01),
            );
            chain = Expr::bin_op(BinOp::Add, chain, term);
        }
        let chain_plan = build_plan(chain).unwrap();
        assert!(
            chain_plan.num_slots <= 3,
            "expected <= 3 slots, got {}",
            chain_plan.num_slots
        );
        assert_disjoint(&chain_plan);

        // Bare clamp and round use 0 arena slots.
        let clamp_plan = build_plan(Expr::call(
            Function::Clamp,
            vec![Expr::column("x"), Expr::literal(0.0), Expr::literal(1.0)],
        ))
        .unwrap();
        assert_eq!(clamp_plan.num_slots, 0);
        let round_plan = build_plan(Expr::call(
            Function::Round,
            vec![Expr::column("x"), Expr::literal(2.0)],
        ))
        .unwrap();
        assert_eq!(round_plan.num_slots, 0);

        // Diamond DAG (s * s) and ternary if_then_else reuse slots safely without double-free.
        let shared = Expr::bin_op(BinOp::Add, Expr::column("x"), Expr::column("y"));
        let diamond = Expr::bin_op(BinOp::Mul, shared.clone(), shared.clone());
        let ite = Expr::if_then_else(
            Expr::bin_op(BinOp::Gt, diamond.clone(), Expr::literal(0.0)),
            diamond,
            shared,
        );
        let ite_plan = build_plan(ite).unwrap();
        assert_disjoint(&ite_plan);
    }
}
