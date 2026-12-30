//! Native and wasm32 public Core controls for growth, quote and solver arithmetic.
//!
//! Independent offline worksheet, v1. Binary64 inputs were lifted exactly into
//! Python Decimal, evaluated at 180 and 360 significant digits, then rounded
//! to nearest binary64. Rational cancellations were also checked algebraically.
//! Monetary amounts share one currency, rates are decimals and times are years.
//! Exact cases compare words. A four-ulp allowance covers composed elementary
//! operations (range reduction, division and logarithm/exponential rounding).

use finstack_quant_core::Error;
use finstack_quant_core::cashflow::{flat_discount_factor, irr, xirr};
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::expr::{CompiledExpr, Expr, Function, SimpleContext};
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::math::growth::{
    annualize_log_growth, annualize_positive_ratio, compound_cumulative,
    compound_log_growth_with_status, compound_total_with_status,
};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::math::{
    Compounding, scale_mul_exp, stable_log_cross_ratio, stable_positive_log_ratio,
    stable_second_growth_diff, stable_signed_log_ratio,
};

fn close(actual: f64, reference: f64) {
    assert!(actual.is_normal());
    assert_eq!(actual.is_sign_negative(), reference.is_sign_negative());
    assert!(
        actual.to_bits().abs_diff(reference.to_bits()) <= 4,
        "actual {actual:e}, reference {reference:e}"
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
pub(crate) fn check_growth() {
    decimal_returns();
    positive_levels();
    quote_conventions();
    dated_cashflows();
    expression_arithmetic();
}

fn decimal_returns() {
    let result = compound_total_with_status(&[0.125, -0.0625])
        .expect("valid returns")
        .expect("nonempty history");
    assert!(!result.terminal);
    assert_eq!(result.total_return, 0.0546875);
    close(result.log_growth, 0.053244514518812285);
    let flat = compound_total_with_status(&[1.0, -0.5])
        .expect("offsetting returns")
        .expect("nonempty history");
    assert_eq!(flat.total_return.to_bits(), 0);
    assert_eq!(flat.log_growth.to_bits(), 0);
    let cancelled = compound_cumulative(&[1e-17, -1e-17, -1.0]).expect("valid wipeout");
    assert_eq!(cancelled, [1e-17, -1.0000000000000001e-34, -1.0]);
    assert!(matches!(
        compound_cumulative(&[-1.0, 0.0]),
        Err(Error::Validation(_))
    ));
    let u = f64::from_bits(1);
    // The exact residual is -2^-2148. A zero result would imply a flat path.
    assert!(matches!(
        compound_cumulative(&[u, -u]),
        Err(Error::Internal(_))
    ));
    assert!(matches!(
        compound_log_growth_with_status(&[u, -u]),
        Err(Error::Internal(_))
    ));
    for tiny in [u, -u, 1e-17, -1e-17] {
        assert_eq!(
            annualize_log_growth(tiny, false, 1.0, "annual")
                .expect("representable annual log growth")
                .to_bits(),
            tiny.to_bits()
        );
    }
    assert!(matches!(
        annualize_log_growth(u, false, 2.0, "annual"),
        Err(Error::Internal(_))
    ));
    let nearly_lost = compound_total_with_status(&[-0.9999999999999999, -0.9999999999999999])
        .expect("finite loss")
        .expect("nonempty history");
    assert!(!nearly_lost.terminal);
    assert_eq!(nearly_lost.annualized_display(1.0).expect("display"), -1.0);
    assert!(matches!(
        annualize_log_growth(-80.0, false, 1.0, "annual"),
        Err(Error::Internal(_))
    ));
    assert_eq!(
        annualize_log_growth(f64::NEG_INFINITY, true, 1.0, "annual").expect("wipeout"),
        -1.0
    );
}

fn positive_levels() {
    close(
        annualize_positive_ratio(100.0, 121.0, 1.75, "level").expect("positive levels"),
        0.11507974192501493,
    );
    assert_eq!(
        annualize_positive_ratio(100.0, 0.0, 1.75, "level").expect("terminal level"),
        -1.0
    );
    assert!(matches!(
        annualize_positive_ratio(100.0, 0.0, 0.0, "level"),
        Err(Error::Validation(_))
    ));
    // (1 + 2^-52)^2 and 1 + 2^-51 compare equal after binary64 multiplication.
    assert_eq!(
        stable_log_cross_ratio(
            1.0000000000000002,
            1.0000000000000002,
            1.0000000000000004,
            1.0
        )
        .expect("nearly equal products")
        .to_bits(),
        0x396f_ffff_ffff_fffc
    );
    assert_eq!(
        stable_second_growth_diff(1.0, 1.0000000000000002, 1.0000000000000004)
            .expect("near-equal returns")
            .to_bits(),
        0xb96f_ffff_ffff_fffe
    );
    close(
        stable_positive_log_ratio(f64::MAX, f64::from_bits(1)).expect("finite log ratio"),
        1454.2227848147652,
    );
    assert_eq!(
        stable_signed_log_ratio(-1.0, 2.0).expect("opposite signs"),
        None
    );
    assert!(matches!(
        stable_positive_log_ratio(-1.0, 2.0),
        Err(Error::Validation(_))
    ));
    close(
        scale_mul_exp(1e-300, 900.0).expect("recover large shift"),
        7.328814222307422e90,
    );
    close(
        scale_mul_exp(1e300, -900.0).expect("recover small shift"),
        1.3644772123656828e-91,
    );
    assert!(matches!(
        scale_mul_exp(1e300, 900.0),
        Err(Error::Validation(_))
    ));
}

fn quote_conventions() {
    let semi = Compounding::SEMI_ANNUAL;
    let continuous = Compounding::Continuous;
    let simple = Compounding::Simple;
    close(
        Compounding::ANNUAL
            .df_from_rate(0.05, 1.75)
            .expect("annual"),
        0.9181607568517363,
    );
    close(
        semi.df_from_rate(0.05, 1.75).expect("semiannual"),
        0.9172051215968099,
    );
    close(
        semi.rate_from_df(0.875, 1.75).expect("inverse"),
        0.07777790348286563,
    );
    close(
        simple.convert_rate(0.05, 1.75, &semi).expect("positive"),
        0.04851126849222225,
    );
    close(
        continuous
            .convert_rate(-0.05, 1.75, &simple)
            .expect("negative"),
        -0.04787493048521279,
    );
    close(
        semi.continuous_spread_shift(0.05, 1e-17)
            .expect("tiny shift"),
        9.753099120283327e-18,
    );
    close(
        semi.continuous_spread_shift(-2000.0, 0.0075)
            .expect("extreme curve"),
        1988.8280011220004,
    );
    close(
        semi.spread_discount_factor(0.875, 1.75, 0.0075)
            .expect("periodic"),
        0.864034712069617,
    );
    close(
        simple
            .spread_discount_factor(0.875, 1.75, 0.0075)
            .expect("simple"),
        0.8650652660848073,
    );
    close(
        continuous
            .spread_discount_factor(1e-300, 1.0, -900.0)
            .expect("restored level"),
        7.328814222307422e90,
    );
    assert!(matches!(
        semi.df_from_rate(-2.0, 1.0),
        Err(Error::Validation(_))
    ));
    assert!(matches!(
        semi.continuous_spread_shift(0.0, -2.0),
        Err(Error::Validation(_))
    ));
    close(
        flat_discount_factor(0.05, 1.75).expect("continuous"),
        0.9162188716508776,
    );
    assert!(matches!(
        flat_discount_factor(900.0, 1.0),
        Err(Error::Validation(_))
    ));
}

fn dated_cashflows() {
    let start = Date::from_ordinal_date(2024, 1).expect("January 1");
    let end = Date::from_ordinal_date(2025, 35).expect("February 4");
    // 400 actual days, ACT/365F. The last two amounts net on the same date.
    close(
        xirr(&[(end, 114.0), (start, -100.0), (end, -3.0)]).expect("dated"),
        0.09991017126496995,
    );
    close(irr(&[-100.0, 0.0, 121.0]).expect("two periods"), 0.1);
    close(
        irr(&[-1e18, 1.0000000000000002e18]).expect("large close amounts"),
        2.56e-16,
    );
    // -1 + 2/g - 1/g^2 = -(g - 1)^2 / g^2: the only root is the double root
    // r = 0, where the scan starts and the residual is exactly zero.
    assert_eq!(irr(&[-1.0, 2.0, -1.0]).expect("double root at zero"), 0.0);
    let curve = ForwardCurve::builder("USD-SOFR")
        .base_date(start)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (0.5, 0.9999999999999999),
            (1.0, 0.96875),
            (2.0, 0.9375),
        ])
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Error)
        .build()
        .expect("admitted forward curve");
    close(
        curve
            .rate_between(1.0, 2.0, 0.25)
            .expect("contract accrual"),
        0.13333333333333333,
    );
    close(
        curve.rate_between(0.0, 0.5, 0.5).expect("tiny change"),
        2.2204460492503136e-16,
    );
    assert!(matches!(
        curve.rate_between(1.0, 2.0, 0.0),
        Err(Error::Validation(_))
    ));
}

fn expression_arithmetic() {
    let context = SimpleContext::new(["x"]).expect("one column");
    for (function, reference) in [
        (Function::Ln, 0.4054651081081644),
        (Function::Log10, 0.17609125905568124),
        (Function::Exp, 4.4816890703380645),
    ] {
        for operand in [Expr::literal(1.5), Expr::column("x")] {
            let expr = CompiledExpr::new(Expr::call(function, vec![operand])).expect("compile");
            let out = expr.eval(&context, &[&[1.5]], 1).expect("evaluate");
            close(out[0], reference);
        }
    }
    let power = CompiledExpr::new(Expr::call(
        Function::Pow,
        vec![Expr::column("x"), Expr::literal(1.25)],
    ))
    .expect("compile pow");
    let out = power
        .eval(&context, &[&[1.5, f64::NAN]], 2)
        .expect("evaluate pow");
    close(out[0], 1.6600228795504823);
    assert!(out[1].is_nan());
    assert!(matches!(
        power.eval(&context, &[&[1.5, -1.5]], 2),
        Err(Error::ExpressionEvaluation { row: 1, .. })
    ));
}

#[test]
fn compound_growth_handles_large_returns_and_bounded_denominator_shift() {
    use finstack_quant_core::math::growth::compound_total;
    let a = compound_total(&[0.6, 0.1, 0.1]).expect("non-cancelling sequence");
    let b = compound_total(&[0.1, 0.6, 0.1]).expect("reordered sequence");
    // Exact decimal: 1.6 * 1.1 * 1.1 - 1 = 0.936.
    assert!((a.unwrap() - 0.936).abs() <= 1e-15);
    assert!((b.unwrap() - 0.936).abs() <= 1e-15);
    let near_wipeout = vec![(-1.0_f64).next_up(); 2048];
    assert_eq!(compound_total(&near_wipeout).expect("bounded"), Some(-1.0));
}
