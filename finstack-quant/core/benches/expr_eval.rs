//! Compilation and evaluation benchmarks for the core expression DAG engine.
//!
//! `expr_eval`, `expr_branch_and_div`, `expr_scalar_functions`, and
//! `expr_nan_columns` measure compile-excluded evaluation over prepared multirow
//! columns (including per-call buffers, root-result copy, and output
//! destruction). `expr_compile` measures cloning a prepared
//! `Expr` AST and compiling it via `CompiledExpr::new`. `expr_one_row` compiles
//! and evaluates a single row, which is how the composite instrument sizes each
//! leg. All cases are separate from the statements crate's period-aware
//! evaluator.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::expr::{BinOp, CompiledExpr, Expr, Function, SimpleContext};
use std::hint::black_box;

// NumPy binary64 controls retain signed zero and intermediate rounding.
// Null marks a required NaN. Only transcendental functions and two-decimal
// rounding allow an absolute difference from the independent worksheet.
fn check_rows(actual: &[f64], case: &str, tolerance: Option<f64>) {
    let mut references: std::collections::BTreeMap<String, Vec<Option<f64>>> =
        serde_json::from_str(include_str!("data/expression.json")).expect("expression controls");
    let expected = references.remove(case).expect("expression case");
    assert_eq!(actual.len(), expected.len());
    for (row, (&value, reference)) in actual.iter().zip(expected).enumerate() {
        match (reference, tolerance) {
            (None, _) => assert!(value.is_nan(), "{case} row {row} must be NaN"),
            (Some(target), None) => {
                assert_eq!(value.to_bits(), target.to_bits(), "{case} row {row}")
            }
            (Some(target), Some(bound)) => assert!(
                (value - target).abs() <= bound,
                "{case} row {row}, got {value}, expected {target}"
            ),
        }
    }
}

/// Build an arithmetic chain over distinct columns, sharing the 0.5 literal.
fn build_expr(n_cols: usize) -> Expr {
    let mut acc = Expr::column("c0");
    for i in 1..n_cols {
        let col = Expr::column(format!("c{i}"));
        let term = match i % 4 {
            0 => Expr::bin_op(BinOp::Add, acc, col),
            1 => Expr::bin_op(BinOp::Sub, acc, col),
            2 => Expr::bin_op(BinOp::Mul, acc, col),
            _ => Expr::bin_op(
                BinOp::Add,
                acc,
                Expr::bin_op(BinOp::Mul, col, Expr::literal(0.5)),
            ),
        };
        acc = term;
    }
    acc
}

fn benchmark_eval(c: &mut Criterion) {
    let mut group = c.benchmark_group("expr_eval");

    for &(n_cols, n_rows) in &[(8usize, 64usize), (16, 256), (30, 256)] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{n_cols}cols_{n_rows}rows")),
            &(n_cols, n_rows),
            |b, _| {
                // Criterion selects this case before any fixture or preflight work.
                let names: Vec<String> = (0..n_cols).map(|i| format!("c{i}")).collect();
                let ctx = SimpleContext::new(names).expect("context");
                let data: Vec<Vec<f64>> = (0..n_cols)
                    .map(|i| {
                        (0..n_rows)
                            .map(|r| ((i + 1) as f64) * 0.1 + (r as f64) * 0.01)
                            .collect()
                    })
                    .collect();
                let cols: Vec<&[f64]> = data.iter().map(Vec::as_slice).collect();
                let compiled =
                    CompiledExpr::new(build_expr(n_cols)).expect("elementwise expression compiles");

                let checked = compiled.eval(&ctx, &cols, n_rows).expect("preflight eval");
                assert_eq!(checked.len(), n_rows);
                check_rows(&checked, &format!("chain_{n_cols}"), None);
                drop(checked);

                b.iter(|| {
                    let res = compiled
                        .eval(black_box(&ctx), black_box(&cols), n_rows)
                        .expect("eval");
                    black_box(res)
                });
            },
        );
    }

    group.finish();
}

fn benchmark_compile(c: &mut Criterion) {
    let mut group = c.benchmark_group("expr_compile");

    for n_cols in [8usize, 16, 30] {
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{n_cols}cols")),
            &n_cols,
            |b, &n_cols| {
                let expr = build_expr(n_cols);
                let names: Vec<String> = (0..n_cols).map(|i| format!("c{i}")).collect();
                let ctx = SimpleContext::new(names).expect("context");
                let data: Vec<Vec<f64>> = (0..n_cols)
                    .map(|i| {
                        (0..16)
                            .map(|r| (i + 1) as f64 * 0.1 + r as f64 * 0.01)
                            .collect()
                    })
                    .collect();
                let cols: Vec<&[f64]> = data.iter().map(Vec::as_slice).collect();
                let compiled = CompiledExpr::new(expr.clone()).expect("compile preflight");
                let checked = compiled.eval(&ctx, &cols, 16).expect("eval preflight");
                assert_eq!(checked.len(), 16);
                check_rows(&checked, &format!("compile_{n_cols}"), None);
                drop((compiled, checked));

                b.iter(|| {
                    let compiled =
                        CompiledExpr::new(black_box(expr.clone())).expect("compile expr");
                    black_box(compiled)
                });
            },
        );
    }

    group.finish();
}

fn build_branch_div_expr() -> Expr {
    let c0 = Expr::column("c0");
    let c1 = Expr::column("c1");
    let c2 = Expr::column("c2");
    let cond = Expr::bin_op(
        BinOp::And,
        Expr::bin_op(BinOp::Gt, c0.clone(), Expr::literal(1.0)),
        Expr::bin_op(BinOp::Le, c1.clone(), Expr::literal(2.5)),
    );
    let then_branch = Expr::bin_op(BinOp::Div, c0.clone(), c2.clone());
    let else_branch = Expr::bin_op(BinOp::Div, Expr::bin_op(BinOp::Add, c0, c1), c2);
    Expr::if_then_else(cond, then_branch, else_branch)
}

fn benchmark_branch_and_div(c: &mut Criterion) {
    let mut group = c.benchmark_group("expr_branch_and_div");
    const N_ROWS: usize = 256;

    group.bench_function("if_then_else_div_cmp_256rows", |b| {
        let ctx = SimpleContext::new(vec!["c0".to_string(), "c1".to_string(), "c2".to_string()])
            .expect("ctx");
        let c0: Vec<f64> = (0..N_ROWS).map(|r| 0.2 + (r % 25) as f64 * 0.1).collect();
        let c1: Vec<f64> = (0..N_ROWS).map(|r| 0.5 + (r % 30) as f64 * 0.1).collect();
        // Strictly positive denominator >= 1.0 so both eagerly evaluated branches are domain-valid.
        let c2: Vec<f64> = (0..N_ROWS).map(|r| 1.0 + (r % 16) as f64 * 0.25).collect();
        let cols: Vec<&[f64]> = vec![&c0, &c1, &c2];
        let compiled = CompiledExpr::new(build_branch_div_expr()).expect("branch expr compiles");

        let checked = compiled.eval(&ctx, &cols, N_ROWS).expect("preflight");
        assert_eq!(checked.len(), N_ROWS);
        check_rows(&checked, "branch", None);
        drop(checked);

        b.iter(|| {
            black_box(
                compiled
                    .eval(black_box(&ctx), black_box(&cols), N_ROWS)
                    .expect("eval"),
            )
        });
    });

    group.finish();
}

fn benchmark_scalar_functions(c: &mut Criterion) {
    let mut group = c.benchmark_group("expr_scalar_functions");
    const N_ROWS: usize = 256;

    group.bench_function("abs_sqrt_exp_ln_256rows", |b| {
        let ctx = SimpleContext::new(vec!["c0".to_string(), "c1".to_string(), "c2".to_string()])
            .expect("ctx");
        let c0: Vec<f64> = (0..N_ROWS).map(|r| (r as f64 - 128.0) * 0.01).collect();
        let c1: Vec<f64> = (0..N_ROWS).map(|r| 0.5 + (r % 32) as f64 * 0.1).collect();
        let c2: Vec<f64> = (0..N_ROWS).map(|r| -0.8 + (r % 17) as f64 * 0.1).collect();
        let cols: Vec<&[f64]> = vec![&c0, &c1, &c2];
        let expr = Expr::bin_op(
            BinOp::Add,
            Expr::bin_op(
                BinOp::Add,
                Expr::call(Function::Abs, vec![Expr::column("c0")]),
                Expr::call(Function::Sqrt, vec![Expr::column("c1")]),
            ),
            Expr::bin_op(
                BinOp::Add,
                Expr::call(Function::Exp, vec![Expr::column("c2")]),
                Expr::call(Function::Ln, vec![Expr::column("c1")]),
            ),
        );
        let compiled = CompiledExpr::new(expr).expect("scalar fns compile");
        let checked = compiled.eval(&ctx, &cols, N_ROWS).expect("preflight");
        assert_eq!(checked.len(), N_ROWS);
        check_rows(&checked, "scalar", Some(1e-12));
        drop(checked);

        b.iter(|| {
            black_box(
                compiled
                    .eval(black_box(&ctx), black_box(&cols), N_ROWS)
                    .expect("eval"),
            )
        });
    });

    group.bench_function("clamp_256rows", |b| {
        let ctx = SimpleContext::new(vec!["c0".to_string()]).expect("ctx");
        let c0: Vec<f64> = (0..N_ROWS).map(|r| -0.5 + r as f64 * 0.012).collect();
        let cols: Vec<&[f64]> = vec![&c0];
        let expr = Expr::call(
            Function::Clamp,
            vec![Expr::column("c0"), Expr::literal(0.25), Expr::literal(1.75)],
        );
        let compiled = CompiledExpr::new(expr).expect("clamp compiles");
        let checked = compiled.eval(&ctx, &cols, N_ROWS).expect("preflight");
        check_rows(&checked, "clamp", None);
        drop(checked);

        b.iter(|| {
            black_box(
                compiled
                    .eval(black_box(&ctx), black_box(&cols), N_ROWS)
                    .expect("eval"),
            )
        });
    });

    group.bench_function("round_0dp_256rows", |b| {
        let ctx = SimpleContext::new(vec!["c0".to_string()]).expect("ctx");
        let c0: Vec<f64> = (0..N_ROWS).map(|r| -10.13 + r as f64 * 0.0713).collect();
        let cols: Vec<&[f64]> = vec![&c0];
        let expr = Expr::call(Function::Round, vec![Expr::column("c0")]);
        let compiled = CompiledExpr::new(expr).expect("round 0dp compiles");
        let checked = compiled.eval(&ctx, &cols, N_ROWS).expect("preflight");
        check_rows(&checked, "round_0", None);
        drop(checked);

        b.iter(|| {
            black_box(
                compiled
                    .eval(black_box(&ctx), black_box(&cols), N_ROWS)
                    .expect("eval"),
            )
        });
    });

    group.bench_function("round_2dp_256rows", |b| {
        let ctx = SimpleContext::new(vec!["c0".to_string()]).expect("ctx");
        // Even thousandths keep (x * 100).fract() in {0.0, 0.2, 0.4, 0.6, 0.8}, away from 0.5 ties.
        let c0: Vec<f64> = (0..N_ROWS).map(|r| 0.132 + r as f64 * 0.072).collect();
        let cols: Vec<&[f64]> = vec![&c0];
        let expr = Expr::call(
            Function::Round,
            vec![Expr::column("c0"), Expr::literal(2.0)],
        );
        let compiled = CompiledExpr::new(expr).expect("round 2dp compiles");
        let checked = compiled.eval(&ctx, &cols, N_ROWS).expect("preflight");
        check_rows(&checked, "round_2", Some(1e-12));
        drop(checked);

        b.iter(|| {
            black_box(
                compiled
                    .eval(black_box(&ctx), black_box(&cols), N_ROWS)
                    .expect("eval"),
            )
        });
    });

    group.finish();
}

fn benchmark_nan_columns(c: &mut Criterion) {
    let mut group = c.benchmark_group("expr_nan_columns");
    const N_ROWS: usize = 256;

    group.bench_function("arithmetic_10pct_nan_256rows", |b| {
        let n_cols = 8usize;
        let names: Vec<String> = (0..n_cols).map(|i| format!("c{i}")).collect();
        let ctx = SimpleContext::new(names).expect("context");
        let data: Vec<Vec<f64>> = (0..n_cols)
            .map(|i| {
                (0..N_ROWS)
                    .map(|r| {
                        if i == 1 && r % 10 == 0 {
                            f64::NAN
                        } else {
                            ((i + 1) as f64) * 0.1 + (r as f64) * 0.01
                        }
                    })
                    .collect()
            })
            .collect();
        let cols: Vec<&[f64]> = data.iter().map(Vec::as_slice).collect();
        let compiled = CompiledExpr::new(build_expr(n_cols)).expect("arith compiles");
        let checked = compiled.eval(&ctx, &cols, N_ROWS).expect("preflight");
        check_rows(&checked, "nan_chain", None);
        assert_eq!(checked.iter().filter(|v| v.is_nan()).count(), 26);
        drop(checked);

        b.iter(|| {
            black_box(
                compiled
                    .eval(black_box(&ctx), black_box(&cols), N_ROWS)
                    .expect("eval"),
            )
        });
    });

    group.bench_function("branch_functions_10pct_nan_256rows", |b| {
        let ctx = SimpleContext::new(vec!["c0".to_string(), "c1".to_string(), "c2".to_string()])
            .expect("ctx");
        let c0: Vec<f64> = (0..N_ROWS)
            .map(|r| {
                if r % 10 == 0 {
                    f64::NAN
                } else {
                    0.5 + (r % 25) as f64 * 0.1
                }
            })
            .collect();
        let c1: Vec<f64> = (0..N_ROWS).map(|r| 0.5 + (r % 30) as f64 * 0.1).collect();
        let c2: Vec<f64> = (0..N_ROWS).map(|r| 1.0 + (r % 16) as f64 * 0.25).collect();
        let cols: Vec<&[f64]> = vec![&c0, &c1, &c2];
        let expr = Expr::if_then_else(
            Expr::bin_op(BinOp::Gt, Expr::column("c0"), Expr::literal(1.2)),
            Expr::call(
                Function::Sqrt,
                vec![Expr::bin_op(
                    BinOp::Div,
                    Expr::column("c0"),
                    Expr::column("c2"),
                )],
            ),
            Expr::call(
                Function::Ln,
                vec![Expr::bin_op(
                    BinOp::Add,
                    Expr::column("c1"),
                    Expr::column("c2"),
                )],
            ),
        );
        let compiled = CompiledExpr::new(expr).expect("branch fn nan compiles");
        let checked = compiled.eval(&ctx, &cols, N_ROWS).expect("preflight");
        check_rows(&checked, "nan_branch", Some(1e-12));
        assert_eq!(checked.iter().filter(|v| v.is_nan()).count(), 26);
        drop(checked);

        b.iter(|| {
            black_box(
                compiled
                    .eval(black_box(&ctx), black_box(&cols), N_ROWS)
                    .expect("eval"),
            )
        });
    });

    group.finish();
}

fn benchmark_one_row(c: &mut Criterion) {
    let mut group = c.benchmark_group("expr_one_row");
    let ratio = Expr::bin_op(BinOp::Div, Expr::column("vol_a"), Expr::column("vol_b"));
    let expr = Expr::if_then_else(
        Expr::bin_op(BinOp::Gt, Expr::column("signal"), Expr::literal(0.0)),
        Expr::call(
            Function::Round,
            vec![Expr::bin_op(BinOp::Mul, Expr::literal(-1.0), ratio.clone())],
        ),
        Expr::call(
            Function::Clamp,
            vec![ratio, Expr::literal(-2.0), Expr::literal(2.0)],
        ),
    );
    let ctx = SimpleContext::new(["signal", "vol_a", "vol_b"]).expect("columns");
    let cols: [&[f64]; 3] = [&[-0.5], &[0.2], &[0.16]];
    let compiled = CompiledExpr::try_from(&expr).expect("one-row expression compiles");
    let checked = compiled.eval(&ctx, &cols, 1).expect("preflight");
    // A negative signal selects the ratio 0.20 / 0.16, inside the clamp bounds.
    assert_eq!(checked.len(), 1);
    assert!((checked[0] - 1.25).abs() <= 1e-12);

    group.bench_function("compile_and_eval", |b| {
        b.iter(|| {
            let compiled = CompiledExpr::try_from(black_box(&expr)).expect("compile");
            black_box(compiled.eval(&ctx, black_box(&cols), 1).expect("eval"))
        });
    });
    group.bench_function("eval_only", |b| {
        b.iter(|| black_box(compiled.eval(&ctx, black_box(&cols), 1).expect("eval")));
    });
    group.finish();
}

criterion_group!(
    benches,
    benchmark_one_row,
    benchmark_eval,
    benchmark_compile,
    benchmark_branch_and_div,
    benchmark_scalar_functions,
    benchmark_nan_columns,
);
criterion_main!(benches);
