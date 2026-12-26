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
    dag::{ExecutionPlan, InteriorOp, OperandRef, build_plan},
    eval_functions,
};
use smallvec::SmallVec;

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

fn allocation_error(error: impl std::fmt::Display) -> crate::Error {
    crate::Error::Validation(format!("could not allocate expression rows: {error}"))
}

/// Apply one operation to one row of operands, or describe why it failed.
fn apply(op: InteriorOp, args: [f64; 3]) -> Result<f64, String> {
    let [a, b, c] = args;
    match op {
        InteriorOp::BinOp(op) => bin_op(op, a, b),
        InteriorOp::UnaryOp(UnaryOp::Neg) => Ok(-a),
        InteriorOp::UnaryOp(UnaryOp::Not) | InteriorOp::IfThenElse if a.is_nan() => Ok(f64::NAN),
        InteriorOp::UnaryOp(UnaryOp::Not) => Ok(f64::from(a == 0.0)),
        InteriorOp::IfThenElse => Ok(if a != 0.0 { b } else { c }),
        InteriorOp::Call(function) => eval_functions::call(function, args),
    }
}

/// Binary operators: missing (NaN) operands give a missing result, except that
/// `false AND missing` is false and `true OR missing` is true.
fn bin_op(op: BinOp, l: f64, r: f64) -> Result<f64, String> {
    use std::cmp::Ordering::Equal;
    let is_true = |v: f64| v != 0.0 && !v.is_nan();
    match op {
        BinOp::And if l == 0.0 || r == 0.0 => return Ok(0.0),
        BinOp::Or if is_true(l) || is_true(r) => return Ok(1.0),
        _ if l.is_nan() || r.is_nan() => return Ok(f64::NAN),
        BinOp::Div | BinOp::Mod if r == 0.0 => return Err(format!("{op:?} by zero")),
        _ => {}
    }
    let value = match op {
        BinOp::Add => l + r,
        BinOp::Sub => l - r,
        BinOp::Mul => l * r,
        BinOp::Div => l / r,
        BinOp::Mod => l % r,
        BinOp::Eq => f64::from(l.partial_cmp(&r) == Some(Equal)),
        BinOp::Ne => f64::from(l.partial_cmp(&r) != Some(Equal)),
        BinOp::Lt => f64::from(l < r),
        BinOp::Le => f64::from(l <= r),
        BinOp::Gt => f64::from(l > r),
        BinOp::Ge => f64::from(l >= r),
        // The deciding operands returned above.
        BinOp::And => 1.0,
        BinOp::Or => 0.0,
    };
    if value.is_infinite() {
        return Err(format!("{op:?} produced a nonfinite value"));
    }
    Ok(value)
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

        for (index, column) in cols.iter().enumerate() {
            if column.len() != num_rows {
                return Err(crate::Error::Validation(format!(
                    "column {index} has {} rows, expected {num_rows}",
                    column.len()
                )));
            }
            if let Some(row) = column.iter().position(|value| value.is_infinite()) {
                return Err(crate::Error::Validation(format!(
                    "infinite value in column {index}, row {row}"
                )));
            }
        }

        let mut columns: SmallVec<[&[f64]; 32]> = SmallVec::with_capacity(plan.columns.len());
        for name in &plan.columns {
            let idx = ctx
                .get_index(name)
                .ok_or_else(|| crate::InputError::NotFound {
                    id: format!("expr column:{name}"),
                })?;
            columns.push(cols[idx]);
        }

        // One segment of `num_rows` values per operation, in plan order.
        let total = num_rows.checked_mul(plan.ops.len()).ok_or_else(|| {
            crate::Error::Validation("expression arena size overflows usize".into())
        })?;
        let mut values: SmallVec<[f64; 64]> = SmallVec::new();
        values.try_reserve_exact(total).map_err(allocation_error)?;
        let read = |values: &[f64], operand: OperandRef, row: usize| match operand {
            OperandRef::Column(column) => columns[column as usize][row],
            OperandRef::Literal(value) => value,
            OperandRef::Node(index) => values[index as usize * num_rows + row],
        };
        for op in &plan.ops {
            for row in 0..num_rows {
                let args = op.args.map(|operand| read(&values, operand, row));
                let value =
                    apply(op.op, args).map_err(|message| crate::Error::ExpressionEvaluation {
                        node: u64::from(op.node_id),
                        row,
                        message,
                    })?;
                values.push(value);
            }
        }

        let mut result = Vec::new();
        result
            .try_reserve_exact(num_rows)
            .map_err(allocation_error)?;
        result.extend((0..num_rows).map(|row| read(&values, plan.root, row)));
        Ok(result)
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

        // Column x column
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

        // Column x literal and literal x column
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

        // All-NaN column / 0.0 literal yields all NaNs.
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

        // Literal / column with NaN and overflow precedence.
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
    fn two_thousand_rows_match_fixed_values() {
        let ctx = SimpleContext::new(["x", "y"]).unwrap();
        // Explicit x, y and difference-of-squares values for all 2,000 rows.
        // Offline exact rational arithmetic on half and quarter increments.
        let rows: Vec<[f64; 3]> = serde_json::from_str(include_str!("arena_rows.json")).unwrap();
        let n = 2_000;
        assert_eq!(rows.len(), n);
        let x: Vec<_> = rows.iter().map(|row| row[0]).collect();
        let y: Vec<_> = rows.iter().map(|row| row[1]).collect();

        let sum = Expr::bin_op(BinOp::Add, Expr::column("x"), Expr::column("y"));
        let diff = Expr::bin_op(BinOp::Sub, Expr::column("x"), Expr::column("y"));
        let prod = Expr::bin_op(BinOp::Mul, sum, diff);
        let compiled = CompiledExpr::new(prod).unwrap();
        let out = compiled.eval(&ctx, &[&x, &y], n).unwrap();
        assert_eq!(out.len(), n);
        for (actual, [_, _, expected]) in out.iter().zip(rows) {
            assert_eq!(*actual, expected);
        }
    }
}
