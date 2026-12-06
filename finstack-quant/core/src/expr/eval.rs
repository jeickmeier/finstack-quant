//! Scalar expression evaluation with DAG planning.
//!
//! [`CompiledExpr`] evaluates an elementwise expression tree over `&[f64]`
//! columns. Structurally identical sub-trees are deduplicated into one
//! execution plan at construction, and each plan node is evaluated exactly
//! once per [`CompiledExpr::eval`] call.
//!
//! Windowed, cumulative, positional and reducing functions (`lag`,
//! `rolling_*`, `cumsum`, `std`, `rank`, ...) share the [`Function`] AST but
//! are evaluated only by the `statements` crate's period-aware evaluator;
//! [`CompiledExpr::new`] rejects them (see [`Function::is_scalar_evaluable`]).

use super::{
    ast::*,
    context::SimpleContext,
    dag::{ExecKind, ExecutionPlan, OperandRef, ROOT_SLOT, RootSource, build_plan},
};
use smallvec::{SmallVec, smallvec};

/// Compiled expression with a deduplicated execution plan.
///
/// # Thread Safety
///
/// Immutable after construction: `Send + Sync`, and concurrent [`Self::eval`]
/// calls share one instance without serializing.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::expr::{CompiledExpr, Expr, SimpleContext};
///
/// let ctx = SimpleContext::new(["x"]).expect("unique columns");
/// let x = vec![1.0, 2.0, 3.0];
/// let cols: [&[f64]; 1] = [&x];
/// let expr = CompiledExpr::new(Expr::column("x"))?;
///
/// let out = expr.eval(&ctx, &cols, cols[0].len())?;
/// assert_eq!(out, vec![1.0, 2.0, 3.0]);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
#[derive(Clone, Debug)]
pub struct CompiledExpr {
    /// Execution plan in topological order, built at construction.
    plan: ExecutionPlan,
}

/// Zero-copy resolved input operand for one instruction.
#[derive(Clone, Copy)]
pub(super) enum Operand<'a> {
    /// Borrowed input column or arena slot slice of length `num_rows`.
    Slice { data: &'a [f64], has_nan: bool },
    /// Finite scalar literal (never NaN, never infinite).
    Scalar(f64),
}

impl<'a> Operand<'a> {
    #[inline]
    pub(super) fn has_nan(self) -> bool {
        match self {
            Self::Slice { has_nan, .. } => has_nan,
            Self::Scalar(_) => false,
        }
    }

    #[inline]
    pub(super) fn get(self, row: usize) -> f64 {
        match self {
            Self::Slice { data, .. } => data[row],
            Self::Scalar(v) => v,
        }
    }
}

struct EvalInputs<'a> {
    cols: &'a [&'a [f64]],
    resolved_cols: &'a [usize],
    input_has_nan: &'a [bool],
    num_rows: usize,
}

struct ArenaSlices<'a> {
    before: &'a [f64],
    after: &'a [f64],
    out_slot: usize,
    slot_has_nan: &'a [bool],
}

impl<'a> ArenaSlices<'a> {
    #[inline]
    fn resolve(&self, inputs: &EvalInputs<'a>, operand: OperandRef) -> Operand<'a> {
        match operand {
            OperandRef::Column(c) => {
                let col_idx = inputs.resolved_cols[c as usize];
                Operand::Slice {
                    data: inputs.cols[col_idx],
                    has_nan: inputs.input_has_nan[col_idx],
                }
            }
            OperandRef::Literal(bits) => Operand::Scalar(f64::from_bits(bits)),
            OperandRef::Slot(s) => {
                let s = s as usize;
                debug_assert_ne!(s, self.out_slot);
                let data = if s < self.out_slot {
                    let start = s * inputs.num_rows;
                    &self.before[start..start + inputs.num_rows]
                } else {
                    let start = (s - self.out_slot - 1) * inputs.num_rows;
                    &self.after[start..start + inputs.num_rows]
                };
                Operand::Slice {
                    data,
                    has_nan: self.slot_has_nan[s],
                }
            }
        }
    }
}

#[inline]
fn div_zero_err(node: u64, op: BinOp, row: usize) -> crate::Error {
    crate::Error::ExpressionEvaluation {
        node,
        row,
        message: format!("{op:?} by zero"),
    }
}

#[inline]
fn nonfinite_bin_op_err(node: u64, op: BinOp, row: usize) -> crate::Error {
    crate::Error::ExpressionEvaluation {
        node,
        row,
        message: format!("{op:?} produced a nonfinite value"),
    }
}

fn allocate_vec(len: usize, fill: f64) -> crate::Result<Vec<f64>> {
    let mut values = Vec::new();
    values.try_reserve_exact(len).map_err(|error| {
        crate::Error::Validation(format!("could not allocate expression rows: {error}"))
    })?;
    values.resize(len, fill);
    Ok(values)
}

impl TryFrom<&Expr> for CompiledExpr {
    type Error = crate::Error;

    /// Compile a shared syntax tree without a recursive clone.
    ///
    /// # Arguments
    ///
    /// * `ast` - Borrowed scalar expression tree with the same admission rules as [`Self::new`].
    fn try_from(ast: &Expr) -> crate::Result<Self> {
        Ok(Self {
            plan: super::dag::build_borrowed_plan(ast)?,
        })
    }
}

impl CompiledExpr {
    /// Compile an expression for the scalar evaluator.
    ///
    /// Builds the deduplicated execution plan up front; every evaluation
    /// reuses it.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Validation`] when `ast` calls a function that
    /// only the statements evaluator supports (every non-elementwise
    /// [`Function`]), references the capital structure (`CsRef`), or nests
    /// beyond depth 511 or exceeds 100,000 syntax nodes. Nonfinite literals,
    /// incorrect function arities and invalid round digits are rejected during
    /// compilation. [`Self::eval`] checks column names and data shapes.
    ///
    /// # Arguments
    ///
    /// * `ast` - Expression tree to compile: column references, literals,
    ///   operators, conditionals and elementwise functions only.
    pub fn new(ast: Expr) -> crate::Result<Self> {
        let plan = build_plan(ast)?;
        Ok(Self { plan })
    }

    /// Evaluate all dependencies eagerly and return one value per requested row.
    ///
    /// NaN in a data column denotes missing input. Invalid finite computations,
    /// including those in an unselected branch, fail the entire evaluation.
    ///
    /// # Arguments
    ///
    /// * `ctx` - Exact column names in data order.
    /// * `cols` - Aligned data columns, one per context name. Every value must be finite or NaN.
    /// * `num_rows` - Required length of every column and of the output, including literal-only expressions.
    pub fn eval(
        &self,
        ctx: &SimpleContext,
        cols: &[&[f64]],
        num_rows: usize,
    ) -> crate::Result<Vec<f64>> {
        let plan = &self.plan;
        tracing::debug!(
            row_count = num_rows,
            plan_nodes = plan.total_nodes,
            "evaluating compiled expression"
        );
        if ctx.column_count() != cols.len() {
            return Err(crate::Error::Validation(format!(
                "expected {} input columns, received {}",
                ctx.column_count(),
                cols.len()
            )));
        }

        let mut input_has_nan: SmallVec<[bool; 32]> = SmallVec::with_capacity(cols.len());
        for (index, column) in cols.iter().enumerate() {
            if column.len() != num_rows {
                return Err(crate::Error::Validation(format!(
                    "column {index} has {} rows, expected {num_rows}",
                    column.len()
                )));
            }
            let mut all_finite = true;
            for &v in *column {
                all_finite &= v.is_finite();
            }
            if !all_finite && let Some(row) = column.iter().position(|value| value.is_infinite()) {
                return Err(crate::Error::Validation(format!(
                    "infinite value in column {index}, row {row}"
                )));
            }
            input_has_nan.push(!all_finite);
        }

        let mut resolved_cols: SmallVec<[usize; 32]> = SmallVec::with_capacity(plan.columns.len());
        for name in &plan.columns {
            let idx = ctx
                .get_index(name)
                .ok_or_else(|| crate::InputError::NotFound {
                    id: format!("expr column:{name}"),
                })?;
            resolved_cols.push(idx);
        }

        if num_rows == 0 {
            return Ok(Vec::new());
        }

        match plan.root {
            RootSource::Column(col_idx) => {
                let mut result = Vec::new();
                result.try_reserve_exact(num_rows).map_err(|error| {
                    crate::Error::Validation(format!("could not allocate expression rows: {error}"))
                })?;
                result.extend_from_slice(cols[resolved_cols[col_idx as usize]]);
                return Ok(result);
            }
            RootSource::Literal(bits) => {
                return allocate_vec(num_rows, f64::from_bits(bits));
            }
            RootSource::Computed => {}
        }

        let arena_entries = num_rows.checked_mul(plan.num_slots).ok_or_else(|| {
            crate::Error::Validation("expression arena size overflows usize".into())
        })?;
        let mut result = allocate_vec(num_rows, 0.0)?;
        let inputs = EvalInputs {
            cols,
            resolved_cols: &resolved_cols,
            input_has_nan: &input_has_nan,
            num_rows,
        };

        if arena_entries == 0 {
            Self::eval_ops_into(plan, &inputs, &mut [], &mut result)?;
        } else if arena_entries <= 256 {
            Self::eval_ops_stack_256(plan, &inputs, arena_entries, &mut result)?;
        } else if arena_entries <= 1024 {
            Self::eval_ops_stack_1024(plan, &inputs, arena_entries, &mut result)?;
        } else {
            let mut arena = allocate_vec(arena_entries, 0.0)?;
            Self::eval_ops_into(plan, &inputs, &mut arena, &mut result)?;
        }

        Ok(result)
    }

    #[inline(never)]
    fn eval_ops_stack_256(
        plan: &ExecutionPlan,
        inputs: &EvalInputs<'_>,
        arena_entries: usize,
        result: &mut [f64],
    ) -> crate::Result<()> {
        let mut buf = [0.0_f64; 256];
        Self::eval_ops_into(plan, inputs, &mut buf[..arena_entries], result)
    }

    #[inline(never)]
    fn eval_ops_stack_1024(
        plan: &ExecutionPlan,
        inputs: &EvalInputs<'_>,
        arena_entries: usize,
        result: &mut [f64],
    ) -> crate::Result<()> {
        let mut buf = [0.0_f64; 1024];
        Self::eval_ops_into(plan, inputs, &mut buf[..arena_entries], result)
    }

    fn eval_ops_into(
        plan: &ExecutionPlan,
        inputs: &EvalInputs<'_>,
        arena: &mut [f64],
        result: &mut [f64],
    ) -> crate::Result<()> {
        let mut slot_has_nan: SmallVec<[bool; 16]> = smallvec![false; plan.num_slots];
        let num_rows = inputs.num_rows;

        for op in &plan.ops {
            let (out_slot, before, out, after) = if op.out_slot == ROOT_SLOT {
                (usize::MAX, &arena[..], &mut result[..], &[][..])
            } else {
                let slot = op.out_slot as usize;
                let (before, from_out) = arena.split_at_mut(slot * num_rows);
                let (out, after) = from_out.split_at_mut(num_rows);
                (slot, &before[..], out, &after[..])
            };

            let slices = ArenaSlices {
                before,
                after,
                out_slot,
                slot_has_nan: &slot_has_nan,
            };
            let node = u64::from(op.node_id);

            let out_has_nan = match op.kind {
                ExecKind::BinOp { op, left, right } => {
                    let l = slices.resolve(inputs, left);
                    let r = slices.resolve(inputs, right);
                    Self::eval_bin_op_into(node, op, l, r, out)?
                }
                ExecKind::UnaryOp { op, operand } => {
                    let x = slices.resolve(inputs, operand);
                    Self::eval_unary_op_into(op, x, out)
                }
                ExecKind::IfThenElse {
                    cond,
                    then_val,
                    else_val,
                } => {
                    let c = slices.resolve(inputs, cond);
                    let t = slices.resolve(inputs, then_val);
                    let e = slices.resolve(inputs, else_val);
                    Self::eval_if_then_else_into(c, t, e, out)
                }
                ExecKind::UnaryFn { func, arg } => {
                    let x = slices.resolve(inputs, arg);
                    Self::eval_unary_fn_into(node, func, x, out)?
                }
                ExecKind::Pow { base, exp } => {
                    let b = slices.resolve(inputs, base);
                    let e = slices.resolve(inputs, exp);
                    Self::eval_pow_into(node, b, e, out)?
                }
                ExecKind::Round { arg, digits } => {
                    let x = slices.resolve(inputs, arg);
                    Self::eval_round_into(node, x, digits, out)?
                }
                ExecKind::Clamp { arg, lo, hi } => {
                    let x = slices.resolve(inputs, arg);
                    let l = slices.resolve(inputs, lo);
                    let h = slices.resolve(inputs, hi);
                    Self::eval_clamp_into(node, x, l, h, out)?
                }
            };

            if out_slot != usize::MAX {
                slot_has_nan[out_slot] = out_has_nan;
            }
        }

        Ok(())
    }

    fn eval_bin_op_scalar(node: u64, op: BinOp, l: f64, r: f64) -> crate::Result<f64> {
        let value = match op {
            BinOp::Div | BinOp::Mod if r == 0.0 => return Err(div_zero_err(node, op, 0)),
            BinOp::Add => l + r,
            BinOp::Sub => l - r,
            BinOp::Mul => l * r,
            BinOp::Div => l / r,
            BinOp::Mod => l % r,
            BinOp::Eq => f64::from(l.partial_cmp(&r) == Some(std::cmp::Ordering::Equal)),
            BinOp::Ne => f64::from(l.partial_cmp(&r) != Some(std::cmp::Ordering::Equal)),
            BinOp::Lt => f64::from(l < r),
            BinOp::Le => f64::from(l <= r),
            BinOp::Gt => f64::from(l > r),
            BinOp::Ge => f64::from(l >= r),
            BinOp::And => f64::from((l != 0.0) && (r != 0.0)),
            BinOp::Or => f64::from((l != 0.0) || (r != 0.0)),
        };
        if value.is_infinite() {
            return Err(nonfinite_bin_op_err(node, op, 0));
        }
        Ok(value)
    }

    fn eval_bin_op_into(
        node: u64,
        op: BinOp,
        left: Operand<'_>,
        right: Operand<'_>,
        out: &mut [f64],
    ) -> crate::Result<bool> {
        match (left, right) {
            (Operand::Scalar(l), Operand::Scalar(r)) => {
                let value = Self::eval_bin_op_scalar(node, op, l, r)?;
                out.fill(value);
                Ok(false)
            }
            (
                Operand::Slice {
                    data: l,
                    has_nan: l_nan,
                },
                Operand::Slice {
                    data: r,
                    has_nan: r_nan,
                },
            ) => Self::eval_bin_op_slice_slice(node, op, l, r, l_nan || r_nan, out),
            (Operand::Slice { data: l, has_nan }, Operand::Scalar(r)) => {
                Self::eval_bin_op_slice_scalar(node, op, l, r, has_nan, out)
            }
            (Operand::Scalar(l), Operand::Slice { data: r, has_nan }) => {
                Self::eval_bin_op_scalar_slice(node, op, l, r, has_nan, out)
            }
        }
    }

    fn eval_bin_op_slice_slice(
        node: u64,
        op: BinOp,
        l: &[f64],
        r: &[f64],
        has_nan: bool,
        out: &mut [f64],
    ) -> crate::Result<bool> {
        match op {
            BinOp::Add | BinOp::Sub | BinOp::Mul => {
                let mut any_inf = false;
                match (op, has_nan) {
                    (BinOp::Add, false) => {
                        for ((o, &lv), &rv) in out.iter_mut().zip(l).zip(r) {
                            let v = lv + rv;
                            any_inf |= v.is_infinite();
                            *o = v;
                        }
                    }
                    (BinOp::Add, true) => {
                        for ((o, &lv), &rv) in out.iter_mut().zip(l).zip(r) {
                            let v = lv + rv;
                            any_inf |= v.is_infinite();
                            *o = if v.is_nan() { f64::NAN } else { v };
                        }
                    }
                    (BinOp::Sub, false) => {
                        for ((o, &lv), &rv) in out.iter_mut().zip(l).zip(r) {
                            let v = lv - rv;
                            any_inf |= v.is_infinite();
                            *o = v;
                        }
                    }
                    (BinOp::Sub, true) => {
                        for ((o, &lv), &rv) in out.iter_mut().zip(l).zip(r) {
                            let v = lv - rv;
                            any_inf |= v.is_infinite();
                            *o = if v.is_nan() { f64::NAN } else { v };
                        }
                    }
                    (_, false) => {
                        for ((o, &lv), &rv) in out.iter_mut().zip(l).zip(r) {
                            let v = lv * rv;
                            any_inf |= v.is_infinite();
                            *o = v;
                        }
                    }
                    (_, true) => {
                        for ((o, &lv), &rv) in out.iter_mut().zip(l).zip(r) {
                            let v = lv * rv;
                            any_inf |= v.is_infinite();
                            *o = if v.is_nan() { f64::NAN } else { v };
                        }
                    }
                }
                if any_inf && let Some(row) = out.iter().position(|v| v.is_infinite()) {
                    return Err(nonfinite_bin_op_err(node, op, row));
                }
                Ok(has_nan)
            }
            BinOp::Div => {
                if !has_nan {
                    let mut any_nonfinite = false;
                    for ((o, &lv), &rv) in out.iter_mut().zip(l).zip(r) {
                        let q = lv / rv;
                        any_nonfinite |= !q.is_finite();
                        *o = q;
                    }
                    if any_nonfinite && let Some(row) = out.iter().position(|v| !v.is_finite()) {
                        return Err(if r[row] == 0.0 {
                            div_zero_err(node, op, row)
                        } else {
                            nonfinite_bin_op_err(node, op, row)
                        });
                    }
                    Ok(false)
                } else {
                    let mut any_err = false;
                    for ((o, &lv), &rv) in out.iter_mut().zip(l).zip(r) {
                        let nan_in = lv.is_nan() | rv.is_nan();
                        let q = lv / rv;
                        any_err |= !nan_in & ((rv == 0.0) | q.is_infinite());
                        *o = if nan_in { f64::NAN } else { q };
                    }
                    if any_err {
                        for (row, (&lv, &rv)) in l.iter().zip(r).enumerate() {
                            if lv.is_nan() || rv.is_nan() {
                                continue;
                            }
                            if rv == 0.0 {
                                return Err(div_zero_err(node, op, row));
                            }
                            if (lv / rv).is_infinite() {
                                return Err(nonfinite_bin_op_err(node, op, row));
                            }
                        }
                    }
                    Ok(true)
                }
            }
            BinOp::Mod => {
                if !has_nan {
                    for (row, ((o, &lv), &rv)) in out.iter_mut().zip(l).zip(r).enumerate() {
                        if rv == 0.0 {
                            return Err(div_zero_err(node, op, row));
                        }
                        *o = lv % rv;
                    }
                    Ok(false)
                } else {
                    for (row, ((o, &lv), &rv)) in out.iter_mut().zip(l).zip(r).enumerate() {
                        if lv.is_nan() || rv.is_nan() {
                            *o = f64::NAN;
                        } else if rv == 0.0 {
                            return Err(div_zero_err(node, op, row));
                        } else {
                            *o = lv % rv;
                        }
                    }
                    Ok(true)
                }
            }
            BinOp::Eq => {
                if !has_nan {
                    for ((o, &lv), &rv) in out.iter_mut().zip(l).zip(r) {
                        *o = f64::from(lv.partial_cmp(&rv) == Some(std::cmp::Ordering::Equal));
                    }
                } else {
                    for ((o, &lv), &rv) in out.iter_mut().zip(l).zip(r) {
                        *o = if lv.is_nan() | rv.is_nan() {
                            f64::NAN
                        } else {
                            f64::from(lv.partial_cmp(&rv) == Some(std::cmp::Ordering::Equal))
                        };
                    }
                }
                Ok(has_nan)
            }
            BinOp::Ne => {
                if !has_nan {
                    for ((o, &lv), &rv) in out.iter_mut().zip(l).zip(r) {
                        *o = f64::from(lv.partial_cmp(&rv) != Some(std::cmp::Ordering::Equal));
                    }
                } else {
                    for ((o, &lv), &rv) in out.iter_mut().zip(l).zip(r) {
                        *o = if lv.is_nan() | rv.is_nan() {
                            f64::NAN
                        } else {
                            f64::from(lv.partial_cmp(&rv) != Some(std::cmp::Ordering::Equal))
                        };
                    }
                }
                Ok(has_nan)
            }
            BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                macro_rules! cmp_loop {
                    ($cmp:tt) => {
                        if !has_nan {
                            for ((o, &lv), &rv) in out.iter_mut().zip(l).zip(r) {
                                *o = f64::from(lv $cmp rv);
                            }
                        } else {
                            for ((o, &lv), &rv) in out.iter_mut().zip(l).zip(r) {
                                *o = if lv.is_nan() | rv.is_nan() {
                                    f64::NAN
                                } else {
                                    f64::from(lv $cmp rv)
                                };
                            }
                        }
                    };
                }
                match op {
                    BinOp::Lt => cmp_loop!(<),
                    BinOp::Le => cmp_loop!(<=),
                    BinOp::Gt => cmp_loop!(>),
                    _ => cmp_loop!(>=),
                }
                Ok(has_nan)
            }
            BinOp::And => {
                if !has_nan {
                    for ((o, &lv), &rv) in out.iter_mut().zip(l).zip(r) {
                        *o = f64::from((lv != 0.0) & (rv != 0.0));
                    }
                    Ok(false)
                } else {
                    for ((o, &lv), &rv) in out.iter_mut().zip(l).zip(r) {
                        *o = if (lv == 0.0) | (rv == 0.0) {
                            0.0
                        } else if lv.is_nan() | rv.is_nan() {
                            f64::NAN
                        } else {
                            1.0
                        };
                    }
                    Ok(true)
                }
            }
            BinOp::Or => {
                if !has_nan {
                    for ((o, &lv), &rv) in out.iter_mut().zip(l).zip(r) {
                        *o = f64::from((lv != 0.0) | (rv != 0.0));
                    }
                    Ok(false)
                } else {
                    for ((o, &lv), &rv) in out.iter_mut().zip(l).zip(r) {
                        let lt = lv.abs() > 0.0;
                        let rt = rv.abs() > 0.0;
                        *o = if lt | rt {
                            1.0
                        } else if lv.is_nan() | rv.is_nan() {
                            f64::NAN
                        } else {
                            0.0
                        };
                    }
                    Ok(true)
                }
            }
        }
    }

    fn eval_bin_op_slice_scalar(
        node: u64,
        op: BinOp,
        l: &[f64],
        r: f64,
        has_nan: bool,
        out: &mut [f64],
    ) -> crate::Result<bool> {
        match op {
            BinOp::Add | BinOp::Sub | BinOp::Mul => {
                let mut any_inf = false;
                match (op, has_nan) {
                    (BinOp::Add, false) => {
                        for (o, &lv) in out.iter_mut().zip(l) {
                            let v = lv + r;
                            any_inf |= v.is_infinite();
                            *o = v;
                        }
                    }
                    (BinOp::Add, true) => {
                        for (o, &lv) in out.iter_mut().zip(l) {
                            let v = lv + r;
                            any_inf |= v.is_infinite();
                            *o = if v.is_nan() { f64::NAN } else { v };
                        }
                    }
                    (BinOp::Sub, false) => {
                        for (o, &lv) in out.iter_mut().zip(l) {
                            let v = lv - r;
                            any_inf |= v.is_infinite();
                            *o = v;
                        }
                    }
                    (BinOp::Sub, true) => {
                        for (o, &lv) in out.iter_mut().zip(l) {
                            let v = lv - r;
                            any_inf |= v.is_infinite();
                            *o = if v.is_nan() { f64::NAN } else { v };
                        }
                    }
                    (_, false) => {
                        for (o, &lv) in out.iter_mut().zip(l) {
                            let v = lv * r;
                            any_inf |= v.is_infinite();
                            *o = v;
                        }
                    }
                    (_, true) => {
                        for (o, &lv) in out.iter_mut().zip(l) {
                            let v = lv * r;
                            any_inf |= v.is_infinite();
                            *o = if v.is_nan() { f64::NAN } else { v };
                        }
                    }
                }
                if any_inf && let Some(row) = out.iter().position(|v| v.is_infinite()) {
                    return Err(nonfinite_bin_op_err(node, op, row));
                }
                Ok(has_nan)
            }
            BinOp::Div => {
                if r == 0.0 {
                    if !has_nan {
                        return Err(div_zero_err(node, op, 0));
                    }
                    if let Some(row) = l.iter().position(|v| !v.is_nan()) {
                        return Err(div_zero_err(node, op, row));
                    }
                    out.fill(f64::NAN);
                    return Ok(true);
                }
                let mut any_inf = false;
                if !has_nan {
                    for (o, &lv) in out.iter_mut().zip(l) {
                        let v = lv / r;
                        any_inf |= v.is_infinite();
                        *o = v;
                    }
                } else {
                    for (o, &lv) in out.iter_mut().zip(l) {
                        let v = lv / r;
                        any_inf |= v.is_infinite();
                        *o = if v.is_nan() { f64::NAN } else { v };
                    }
                }
                if any_inf && let Some(row) = out.iter().position(|v| v.is_infinite()) {
                    return Err(nonfinite_bin_op_err(node, op, row));
                }
                Ok(has_nan)
            }
            BinOp::Mod => {
                if r == 0.0 {
                    if !has_nan {
                        return Err(div_zero_err(node, op, 0));
                    }
                    if let Some(row) = l.iter().position(|v| !v.is_nan()) {
                        return Err(div_zero_err(node, op, row));
                    }
                    out.fill(f64::NAN);
                    return Ok(true);
                }
                if !has_nan {
                    for (o, &lv) in out.iter_mut().zip(l) {
                        *o = lv % r;
                    }
                } else {
                    for (o, &lv) in out.iter_mut().zip(l) {
                        *o = if lv.is_nan() { f64::NAN } else { lv % r };
                    }
                }
                Ok(has_nan)
            }
            BinOp::Eq => {
                if !has_nan {
                    for (o, &lv) in out.iter_mut().zip(l) {
                        *o = f64::from(lv.partial_cmp(&r) == Some(std::cmp::Ordering::Equal));
                    }
                } else {
                    for (o, &lv) in out.iter_mut().zip(l) {
                        *o = if lv.is_nan() {
                            f64::NAN
                        } else {
                            f64::from(lv.partial_cmp(&r) == Some(std::cmp::Ordering::Equal))
                        };
                    }
                }
                Ok(has_nan)
            }
            BinOp::Ne => {
                if !has_nan {
                    for (o, &lv) in out.iter_mut().zip(l) {
                        *o = f64::from(lv.partial_cmp(&r) != Some(std::cmp::Ordering::Equal));
                    }
                } else {
                    for (o, &lv) in out.iter_mut().zip(l) {
                        *o = if lv.is_nan() {
                            f64::NAN
                        } else {
                            f64::from(lv.partial_cmp(&r) != Some(std::cmp::Ordering::Equal))
                        };
                    }
                }
                Ok(has_nan)
            }
            BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                macro_rules! cmp_scalar_loop {
                    ($cmp:tt) => {
                        if !has_nan {
                            for (o, &lv) in out.iter_mut().zip(l) {
                                *o = f64::from(lv $cmp r);
                            }
                        } else {
                            for (o, &lv) in out.iter_mut().zip(l) {
                                *o = if lv.is_nan() {
                                    f64::NAN
                                } else {
                                    f64::from(lv $cmp r)
                                };
                            }
                        }
                    };
                }
                match op {
                    BinOp::Lt => cmp_scalar_loop!(<),
                    BinOp::Le => cmp_scalar_loop!(<=),
                    BinOp::Gt => cmp_scalar_loop!(>),
                    _ => cmp_scalar_loop!(>=),
                }
                Ok(has_nan)
            }
            BinOp::And => {
                if r == 0.0 {
                    out.fill(0.0);
                    return Ok(false);
                }
                if !has_nan {
                    for (o, &lv) in out.iter_mut().zip(l) {
                        *o = f64::from(lv != 0.0);
                    }
                    Ok(false)
                } else {
                    for (o, &lv) in out.iter_mut().zip(l) {
                        *o = if lv == 0.0 {
                            0.0
                        } else if lv.is_nan() {
                            f64::NAN
                        } else {
                            1.0
                        };
                    }
                    Ok(true)
                }
            }
            BinOp::Or => {
                if r != 0.0 {
                    out.fill(1.0);
                    return Ok(false);
                }
                if !has_nan {
                    for (o, &lv) in out.iter_mut().zip(l) {
                        *o = f64::from(lv != 0.0);
                    }
                    Ok(false)
                } else {
                    for (o, &lv) in out.iter_mut().zip(l) {
                        *o = if lv.abs() > 0.0 {
                            1.0
                        } else if lv.is_nan() {
                            f64::NAN
                        } else {
                            0.0
                        };
                    }
                    Ok(true)
                }
            }
        }
    }

    fn eval_bin_op_scalar_slice(
        node: u64,
        op: BinOp,
        l: f64,
        r: &[f64],
        has_nan: bool,
        out: &mut [f64],
    ) -> crate::Result<bool> {
        match op {
            BinOp::Add | BinOp::Mul | BinOp::Eq | BinOp::Ne | BinOp::And | BinOp::Or => {
                Self::eval_bin_op_slice_scalar(node, op, r, l, has_nan, out)
            }
            BinOp::Lt => Self::eval_bin_op_slice_scalar(node, BinOp::Gt, r, l, has_nan, out),
            BinOp::Le => Self::eval_bin_op_slice_scalar(node, BinOp::Ge, r, l, has_nan, out),
            BinOp::Gt => Self::eval_bin_op_slice_scalar(node, BinOp::Lt, r, l, has_nan, out),
            BinOp::Ge => Self::eval_bin_op_slice_scalar(node, BinOp::Le, r, l, has_nan, out),
            BinOp::Sub => {
                let mut any_inf = false;
                if !has_nan {
                    for (o, &rv) in out.iter_mut().zip(r) {
                        let v = l - rv;
                        any_inf |= v.is_infinite();
                        *o = v;
                    }
                } else {
                    for (o, &rv) in out.iter_mut().zip(r) {
                        let v = l - rv;
                        any_inf |= v.is_infinite();
                        *o = if v.is_nan() { f64::NAN } else { v };
                    }
                }
                if any_inf && let Some(row) = out.iter().position(|v| v.is_infinite()) {
                    return Err(nonfinite_bin_op_err(node, op, row));
                }
                Ok(has_nan)
            }
            BinOp::Div => {
                if !has_nan {
                    let mut any_nonfinite = false;
                    for (o, &rv) in out.iter_mut().zip(r) {
                        let q = l / rv;
                        any_nonfinite |= !q.is_finite();
                        *o = q;
                    }
                    if any_nonfinite && let Some(row) = out.iter().position(|v| !v.is_finite()) {
                        return Err(if r[row] == 0.0 {
                            div_zero_err(node, op, row)
                        } else {
                            nonfinite_bin_op_err(node, op, row)
                        });
                    }
                    Ok(false)
                } else {
                    let mut any_err = false;
                    for (o, &rv) in out.iter_mut().zip(r) {
                        let nan_in = rv.is_nan();
                        let q = l / rv;
                        any_err |= !nan_in & ((rv == 0.0) | q.is_infinite());
                        *o = if nan_in { f64::NAN } else { q };
                    }
                    if any_err {
                        for (row, &rv) in r.iter().enumerate() {
                            if rv.is_nan() {
                                continue;
                            }
                            if rv == 0.0 {
                                return Err(div_zero_err(node, op, row));
                            }
                            if (l / rv).is_infinite() {
                                return Err(nonfinite_bin_op_err(node, op, row));
                            }
                        }
                    }
                    Ok(true)
                }
            }
            BinOp::Mod => {
                if !has_nan {
                    for (row, (o, &rv)) in out.iter_mut().zip(r).enumerate() {
                        if rv == 0.0 {
                            return Err(div_zero_err(node, op, row));
                        }
                        *o = l % rv;
                    }
                    Ok(false)
                } else {
                    for (row, (o, &rv)) in out.iter_mut().zip(r).enumerate() {
                        if rv.is_nan() {
                            *o = f64::NAN;
                        } else if rv == 0.0 {
                            return Err(div_zero_err(node, op, row));
                        } else {
                            *o = l % rv;
                        }
                    }
                    Ok(true)
                }
            }
        }
    }

    #[inline]
    fn eval_unary_op_into(op: UnaryOp, operand: Operand<'_>, out: &mut [f64]) -> bool {
        match operand {
            Operand::Scalar(v) => {
                let value = match op {
                    UnaryOp::Neg => -v,
                    UnaryOp::Not => f64::from(v == 0.0),
                };
                out.fill(value);
                false
            }
            Operand::Slice { data, has_nan } => match op {
                UnaryOp::Neg => {
                    for (o, &v) in out.iter_mut().zip(data) {
                        *o = -v;
                    }
                    has_nan
                }
                UnaryOp::Not => {
                    if !has_nan {
                        for (o, &v) in out.iter_mut().zip(data) {
                            *o = f64::from(v == 0.0);
                        }
                        false
                    } else {
                        for (o, &v) in out.iter_mut().zip(data) {
                            *o = if v.is_nan() {
                                f64::NAN
                            } else {
                                f64::from(v == 0.0)
                            };
                        }
                        true
                    }
                }
            },
        }
    }

    fn eval_if_then_else_into(
        cond: Operand<'_>,
        then_op: Operand<'_>,
        else_op: Operand<'_>,
        out: &mut [f64],
    ) -> bool {
        let Operand::Slice {
            data: c,
            has_nan: c_nan,
        } = cond
        else {
            let chosen = match cond {
                Operand::Scalar(cv) if cv != 0.0 => then_op,
                _ => else_op,
            };
            match chosen {
                Operand::Slice { data, has_nan } => {
                    out.copy_from_slice(data);
                    return has_nan;
                }
                Operand::Scalar(v) => {
                    out.fill(v);
                    return false;
                }
            }
        };

        match (then_op, else_op, c_nan) {
            (Operand::Slice { data: t, .. }, Operand::Slice { data: e, .. }, false) => {
                for (((o, &cv), &tv), &ev) in out.iter_mut().zip(c).zip(t).zip(e) {
                    *o = if cv != 0.0 { tv } else { ev };
                }
            }
            (Operand::Slice { data: t, .. }, Operand::Slice { data: e, .. }, true) => {
                for (((o, &cv), &tv), &ev) in out.iter_mut().zip(c).zip(t).zip(e) {
                    let chosen = if cv != 0.0 { tv } else { ev };
                    *o = if cv.is_nan() { f64::NAN } else { chosen };
                }
            }
            (Operand::Slice { data: t, .. }, Operand::Scalar(ev), false) => {
                for ((o, &cv), &tv) in out.iter_mut().zip(c).zip(t) {
                    *o = if cv != 0.0 { tv } else { ev };
                }
            }
            (Operand::Slice { data: t, .. }, Operand::Scalar(ev), true) => {
                for ((o, &cv), &tv) in out.iter_mut().zip(c).zip(t) {
                    let chosen = if cv != 0.0 { tv } else { ev };
                    *o = if cv.is_nan() { f64::NAN } else { chosen };
                }
            }
            (Operand::Scalar(tv), Operand::Slice { data: e, .. }, false) => {
                for ((o, &cv), &ev) in out.iter_mut().zip(c).zip(e) {
                    *o = if cv != 0.0 { tv } else { ev };
                }
            }
            (Operand::Scalar(tv), Operand::Slice { data: e, .. }, true) => {
                for ((o, &cv), &ev) in out.iter_mut().zip(c).zip(e) {
                    let chosen = if cv != 0.0 { tv } else { ev };
                    *o = if cv.is_nan() { f64::NAN } else { chosen };
                }
            }
            (Operand::Scalar(tv), Operand::Scalar(ev), false) => {
                for (o, &cv) in out.iter_mut().zip(c) {
                    *o = if cv != 0.0 { tv } else { ev };
                }
            }
            (Operand::Scalar(tv), Operand::Scalar(ev), true) => {
                for (o, &cv) in out.iter_mut().zip(c) {
                    let chosen = if cv != 0.0 { tv } else { ev };
                    *o = if cv.is_nan() { f64::NAN } else { chosen };
                }
            }
        }
        c_nan || then_op.has_nan() || else_op.has_nan()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::expr::{BinOp, Expr, SimpleContext, UnaryOp};

    fn sample_context() -> (SimpleContext, Vec<Vec<f64>>) {
        let ctx = SimpleContext::new(["x", "y"]).expect("unique columns");
        let data = vec![vec![0.2, 0.5, 3.0, 4.0], vec![0.5, 1.5, 2.5, 3.5]];
        (ctx, data)
    }

    #[test]
    fn undefined_spread_and_missing_logical_inputs_remain_distinct() {
        let ctx = SimpleContext::new(["spread"]).unwrap();
        let spread = Expr::column("spread");
        let ratio = Expr::bin_op(
            BinOp::Div,
            spread.clone(),
            Expr::call(Function::Abs, vec![spread.clone()]),
        );
        let expr = Expr::if_then_else(
            Expr::bin_op(BinOp::Gt, ratio, Expr::literal(0.0)),
            Expr::literal(1.0),
            Expr::literal(-1.0),
        );
        let compiled = CompiledExpr::new(expr).unwrap();
        assert!(
            compiled
                .eval(&ctx, &[&[0.0]], 1)
                .unwrap_err()
                .to_string()
                .contains("by zero")
        );
        assert_eq!(
            compiled.eval(&ctx, &[&[1.0, -2.0]], 2).unwrap(),
            vec![1.0, -1.0]
        );
        for op in [
            BinOp::Eq,
            BinOp::Ne,
            BinOp::Lt,
            BinOp::Le,
            BinOp::Gt,
            BinOp::Ge,
        ] {
            let comparison =
                CompiledExpr::new(Expr::bin_op(op, spread.clone(), Expr::literal(0.0))).unwrap();
            assert!(comparison.eval(&ctx, &[&[f64::NAN]], 1).unwrap()[0].is_nan());
        }
        for (op, other, expected) in [
            (BinOp::And, 0.0, 0.0),
            (BinOp::And, 1.0, f64::NAN),
            (BinOp::Or, 1.0, 1.0),
            (BinOp::Or, 0.0, f64::NAN),
        ] {
            let expression =
                CompiledExpr::new(Expr::bin_op(op, spread.clone(), Expr::literal(other))).unwrap();
            let actual = expression.eval(&ctx, &[&[f64::NAN]], 1).unwrap()[0];
            assert_eq!(actual.to_bits(), expected.to_bits());
        }
    }

    #[test]
    fn eval_plans_if_binop_and_unary_nodes() {
        let (ctx, data) = sample_context();
        let cols: Vec<&[f64]> = data.iter().map(|v| v.as_slice()).collect();

        let condition = Expr::bin_op(BinOp::Gt, Expr::column("x"), Expr::column("y"));
        let then_branch = Expr::column("x");
        let else_branch = Expr::unary_op(UnaryOp::Neg, Expr::column("y"));
        let expr = Expr::if_then_else(condition, then_branch, else_branch);

        let compiled = CompiledExpr::new(expr).expect("elementwise expression compiles");
        let result = compiled.eval(&ctx, &cols, cols[0].len()).unwrap();

        assert_eq!(result.len(), 4);
        assert!((result[0] + 0.5).abs() < 1e-12);
        assert!((result[1] + 1.5).abs() < 1e-12);
        assert!((result[2] - 3.0).abs() < 1e-12);
        assert!((result[3] - 4.0).abs() < 1e-12);
    }

    #[test]
    fn new_rejects_statements_layer_functions_and_capital_structure_references() {
        let elementwise = Expr::call(Function::Abs, vec![Expr::column("x")]);
        assert!(CompiledExpr::new(elementwise).is_ok());

        for fun in [
            Function::RollingMean,
            Function::Lag,
            Function::CumSum,
            Function::Std,
            Function::Rank,
            Function::Ttm,
            Function::Sum,
        ] {
            let expr = Expr::call(fun, vec![Expr::column("x"), Expr::literal(2.0)]);
            let err = CompiledExpr::new(expr).expect_err("statements-layer function is rejected");
            assert!(matches!(err, crate::Error::Validation(_)), "{err}");
        }

        let nested = Expr::bin_op(
            BinOp::Add,
            Expr::column("x"),
            Expr::call(Function::Median, vec![Expr::column("x")]),
        );
        assert!(CompiledExpr::new(nested).is_err());
        assert!(CompiledExpr::new(Expr::cs_ref("debt", "total")).is_err());
    }

    #[test]
    fn nan_condition_propagates_in_if_then_else() {
        let ctx = SimpleContext::new(["c", "a", "b"]).expect("unique columns");
        let c = [f64::NAN, 1.0, 0.0];
        let a = [10.0, 10.0, 10.0];
        let b = [20.0, 20.0, 20.0];
        let cols = [c.as_slice(), a.as_slice(), b.as_slice()];

        let ite = CompiledExpr::new(Expr::if_then_else(
            Expr::column("c"),
            Expr::column("a"),
            Expr::column("b"),
        ))
        .expect("compiled");
        let res = ite.eval(&ctx, &cols, cols[0].len()).expect("eval");
        assert!(res[0].is_nan());
        assert_eq!(res[1], 10.0);
        assert_eq!(res[2], 20.0);
    }

    #[test]
    fn kleene_all_nine_cells_and_scalar_combinations() {
        let neg_nan = -f64::NAN;
        let vals = [0.0, -0.0, 1.0, -2.5, f64::NAN, neg_nan];
        let ctx = SimpleContext::new(["a", "b"]).unwrap();

        let expected_and = |l: f64, r: f64| -> f64 {
            if l == 0.0 || r == 0.0 {
                0.0
            } else if l.is_nan() || r.is_nan() {
                f64::NAN
            } else {
                1.0
            }
        };
        let expected_or = |l: f64, r: f64| -> f64 {
            if (!l.is_nan() && l != 0.0) || (!r.is_nan() && r != 0.0) {
                1.0
            } else if l.is_nan() || r.is_nan() {
                f64::NAN
            } else {
                0.0
            }
        };

        // Slice x Slice
        let mut a = Vec::new();
        let mut b = Vec::new();
        for &lv in &vals {
            for &rv in &vals {
                a.push(lv);
                b.push(rv);
            }
        }
        let and_ss = CompiledExpr::new(Expr::bin_op(
            BinOp::And,
            Expr::column("a"),
            Expr::column("b"),
        ))
        .unwrap();
        let or_ss = CompiledExpr::new(Expr::bin_op(
            BinOp::Or,
            Expr::column("a"),
            Expr::column("b"),
        ))
        .unwrap();
        let and_out = and_ss.eval(&ctx, &[&a, &b], a.len()).unwrap();
        let or_out = or_ss.eval(&ctx, &[&a, &b], a.len()).unwrap();
        for i in 0..a.len() {
            assert_eq!(and_out[i].to_bits(), expected_and(a[i], b[i]).to_bits());
            assert_eq!(or_out[i].to_bits(), expected_or(a[i], b[i]).to_bits());
        }

        // Slice x Scalar and Scalar x Slice for finite literals
        let single_ctx = SimpleContext::new(["a"]).unwrap();
        for &lit in &[0.0, -0.0, 1.0, -3.0] {
            let and_ls = CompiledExpr::new(Expr::bin_op(
                BinOp::And,
                Expr::column("a"),
                Expr::literal(lit),
            ))
            .unwrap();
            let and_sl = CompiledExpr::new(Expr::bin_op(
                BinOp::And,
                Expr::literal(lit),
                Expr::column("a"),
            ))
            .unwrap();
            let or_ls = CompiledExpr::new(Expr::bin_op(
                BinOp::Or,
                Expr::column("a"),
                Expr::literal(lit),
            ))
            .unwrap();
            let or_sl = CompiledExpr::new(Expr::bin_op(
                BinOp::Or,
                Expr::literal(lit),
                Expr::column("a"),
            ))
            .unwrap();

            for (out, exp_fn) in [
                (
                    and_ls.eval(&single_ctx, &[&vals], vals.len()).unwrap(),
                    expected_and as fn(f64, f64) -> f64,
                ),
                (
                    and_sl.eval(&single_ctx, &[&vals], vals.len()).unwrap(),
                    expected_and as fn(f64, f64) -> f64,
                ),
                (
                    or_ls.eval(&single_ctx, &[&vals], vals.len()).unwrap(),
                    expected_or as fn(f64, f64) -> f64,
                ),
                (
                    or_sl.eval(&single_ctx, &[&vals], vals.len()).unwrap(),
                    expected_or as fn(f64, f64) -> f64,
                ),
            ] {
                for (i, &lv) in vals.iter().enumerate() {
                    assert_eq!(out[i].to_bits(), exp_fn(lv, lit).to_bits());
                }
            }
        }

        // Unary Not
        let not_expr = CompiledExpr::new(Expr::unary_op(UnaryOp::Not, Expr::column("a"))).unwrap();
        let not_out = not_expr.eval(&single_ctx, &[&vals], vals.len()).unwrap();
        for (i, &lv) in vals.iter().enumerate() {
            let exp = if lv.is_nan() {
                f64::NAN
            } else {
                f64::from(lv == 0.0)
            };
            assert_eq!(not_out[i].to_bits(), exp.to_bits());
        }
    }

    #[test]
    fn div_and_mod_nan_zero_and_overflow_precedence() {
        let ctx = SimpleContext::new(["a", "b"]).unwrap();
        let div_ss = CompiledExpr::new(Expr::bin_op(
            BinOp::Div,
            Expr::column("a"),
            Expr::column("b"),
        ))
        .unwrap();

        // Row 0 is NaN / 0.0 (valid NaN), row 1 is 0.0 / 0.0 (Div by zero at row 1).
        let err = div_ss
            .eval(&ctx, &[&[f64::NAN, 0.0, f64::MAX], &[0.0, 0.0, 0.5]], 3)
            .unwrap_err();
        assert!(
            matches!(err, crate::Error::ExpressionEvaluation { row: 1, ref message, .. } if message == "Div by zero"),
            "{err:?}"
        );

        // Row 0 is NaN / 0.0, row 1 overflows (Div produced a nonfinite value at row 1).
        let err = div_ss
            .eval(&ctx, &[&[f64::NAN, f64::MAX, 1.0], &[0.0, 0.5, 0.0]], 3)
            .unwrap_err();
        assert!(
            matches!(err, crate::Error::ExpressionEvaluation { row: 1, ref message, .. } if message == "Div produced a nonfinite value"),
            "{err:?}"
        );

        // All-NaN slice / 0.0 literal yields all NaNs.
        let single_ctx = SimpleContext::new(["a"]).unwrap();
        let div_zero = CompiledExpr::new(Expr::bin_op(
            BinOp::Div,
            Expr::column("a"),
            Expr::literal(0.0),
        ))
        .unwrap();
        let out = div_zero
            .eval(&single_ctx, &[&[f64::NAN, f64::NAN]], 2)
            .unwrap();
        assert!(out.iter().all(|v| v.to_bits() == f64::NAN.to_bits()));

        // Scalar / Slice with NaN and overflow precedence.
        let scalar_div = CompiledExpr::new(Expr::bin_op(
            BinOp::Div,
            Expr::literal(f64::MAX),
            Expr::column("a"),
        ))
        .unwrap();
        let err = scalar_div
            .eval(&single_ctx, &[&[f64::NAN, 0.5, 0.0]], 3)
            .unwrap_err();
        assert!(
            matches!(err, crate::Error::ExpressionEvaluation { row: 1, ref message, .. } if message == "Div produced a nonfinite value"),
            "{err:?}"
        );
    }

    #[test]
    fn large_slot_heap_arena_fallback() {
        let ctx = SimpleContext::new(["x", "y"]).unwrap();
        let n = 2_000;
        let x: Vec<f64> = (0..n).map(|i| (i as f64) * 0.5 + 1.0).collect();
        let y: Vec<f64> = (0..n).map(|i| (i as f64) * 0.25 + 2.0).collect();

        // Uses >= 2 slots -> >= 4,000 arena entries (> 1,024 stack threshold).
        let sum = Expr::bin_op(BinOp::Add, Expr::column("x"), Expr::column("y"));
        let diff = Expr::bin_op(BinOp::Sub, Expr::column("x"), Expr::column("y"));
        let prod = Expr::bin_op(BinOp::Mul, sum, diff);
        let compiled = CompiledExpr::new(prod).unwrap();
        let out = compiled.eval(&ctx, &[&x, &y], n).unwrap();
        assert_eq!(out.len(), n);
        for i in 0..n {
            let expected = (x[i] + y[i]) * (x[i] - y[i]);
            assert!((out[i] - expected).abs() < 1e-9);
        }
    }
}
