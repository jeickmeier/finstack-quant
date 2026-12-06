//! Compilation and evaluation benchmarks for the core expression DAG engine.
//!
//! `expr_eval`, `expr_branch_and_div`, `expr_scalar_functions`, and
//! `expr_nan_columns` measure compile-excluded evaluation over prepared multirow
//! columns (including per-call arena/offset allocations, kernels, root-result
//! copy, and output destruction). `expr_compile` measures cloning a prepared
//! `Expr` AST and compiling it via `CompiledExpr::new`. These synthetic
//! many-row cases are separate from the statements crate's period-aware
//! evaluator.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::expr::{BinOp, CompiledExpr, Expr, Function, SimpleContext};
use std::hint::black_box;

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
                for (row, &actual) in checked.iter().enumerate() {
                    // Scalar reference written independently of the AST/evaluator.
                    let expected = data.iter().enumerate().skip(1).fold(
                        data[0][row],
                        |acc, (column, values)| match column % 4 {
                            0 => acc + values[row],
                            1 => acc - values[row],
                            2 => acc * values[row],
                            _ => acc + values[row] * 0.5,
                        },
                    );
                    assert!(actual.is_finite());
                    assert_eq!(actual.to_bits(), expected.to_bits(), "row {row}");
                }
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
                for (row, &actual) in checked.iter().enumerate() {
                    let expected = data.iter().enumerate().skip(1).fold(
                        data[0][row],
                        |acc, (column, values)| match column % 4 {
                            0 => acc + values[row],
                            1 => acc - values[row],
                            2 => acc * values[row],
                            _ => acc + values[row] * 0.5,
                        },
                    );
                    assert_eq!(actual.to_bits(), expected.to_bits(), "row {row}");
                }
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
        let mut then_count = 0usize;
        let mut else_count = 0usize;
        for row in 0..N_ROWS {
            let take_then = c0[row] > 1.0 && c1[row] <= 2.5;
            if take_then {
                then_count += 1;
            } else {
                else_count += 1;
            }
            let expected = if take_then {
                c0[row] / c2[row]
            } else {
                (c0[row] + c1[row]) / c2[row]
            };
            assert_eq!(checked[row].to_bits(), expected.to_bits(), "row {row}");
        }
        assert!(
            then_count > 0 && else_count > 0,
            "both branches must execute"
        );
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
        for row in 0..N_ROWS {
            let expected = (c0[row].abs() + c1[row].sqrt()) + (c2[row].exp() + c1[row].ln());
            assert!(
                (checked[row] - expected).abs() <= 1e-12,
                "row {row}: {} != {expected}",
                checked[row]
            );
        }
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
        for row in 0..N_ROWS {
            let expected = c0[row].clamp(0.25, 1.75);
            assert_eq!(checked[row].to_bits(), expected.to_bits(), "row {row}");
        }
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
        for row in 0..N_ROWS {
            assert_eq!(checked[row].to_bits(), c0[row].round().to_bits());
        }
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
        for row in 0..N_ROWS {
            let expected = (c0[row] * 100.0).round() / 100.0;
            assert!(
                (checked[row] - expected).abs() <= 1e-12,
                "row {row}: {} != {expected}",
                checked[row]
            );
        }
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
        let mut nan_count = 0usize;
        for row in 0..N_ROWS {
            if row % 10 == 0 {
                assert!(checked[row].is_nan(), "row {row} expected NaN");
                nan_count += 1;
            } else {
                let expected =
                    data.iter()
                        .enumerate()
                        .skip(1)
                        .fold(data[0][row], |acc, (column, values)| match column % 4 {
                            0 => acc + values[row],
                            1 => acc - values[row],
                            2 => acc * values[row],
                            _ => acc + values[row] * 0.5,
                        });
                assert_eq!(checked[row].to_bits(), expected.to_bits(), "row {row}");
            }
        }
        assert_eq!(nan_count, 26);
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
        let mut nan_count = 0usize;
        for row in 0..N_ROWS {
            if c0[row].is_nan() {
                assert!(checked[row].is_nan(), "row {row} expected NaN");
                nan_count += 1;
            } else {
                let expected = if c0[row] > 1.2 {
                    (c0[row] / c2[row]).sqrt()
                } else {
                    (c1[row] + c2[row]).ln()
                };
                assert!(
                    (checked[row] - expected).abs() <= 1e-12,
                    "row {row}: {} != {expected}",
                    checked[row]
                );
            }
        }
        assert_eq!(nan_count, 26);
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

criterion_group!(
    benches,
    benchmark_eval,
    benchmark_compile,
    benchmark_branch_and_div,
    benchmark_scalar_functions,
    benchmark_nan_columns,
);
criterion_main!(benches);
