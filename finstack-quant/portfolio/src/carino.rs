//! Exact Carino (1999) multi-period linking, rational arithmetic helpers,
//! and shared attribution metadata checks.

use crate::error::{Error, Result};
use crate::fi_attribution::FiReportingBasis;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::math::elementary;
use finstack_quant_core::math::stats::exact::rational_to_f64;
use num_rational::BigRational;
use num_traits::{One, Signed, ToPrimitive, Zero};

/// Tolerance for legacy float weight-sum checks in excess_return and factor_brinson.
pub(crate) const WEIGHT_TOLERANCE: f64 = 1e-6;

/// Require one side's float weights to sum to 1.0 within [`WEIGHT_TOLERANCE`].
pub(crate) fn check_weights_sum(side_name: &str, total: f64) -> Result<()> {
    if !total.is_finite() || (total - 1.0).abs() > WEIGHT_TOLERANCE {
        return Err(Error::invalid_input(format!(
            "{side_name} weights must sum to 1.0 (got {total})"
        )));
    }
    Ok(())
}

/// Relative tolerance on `|net weight| / gross weight` below which a bucket's
/// per-unit rate is rejected as undefined or numerically explosive.
pub(crate) const NET_WEIGHT_RELATIVE_TOLERANCE: f64 = 1e-6;

/// Convert a finite binary64 value to an exact rational.
pub(crate) fn exact_f64(number: f64, label: &str, field: &str) -> Result<BigRational> {
    BigRational::from_float(number)
        .ok_or_else(|| Error::invalid_input(format!("{label} {field} must be finite")))
}

/// Convert a `Decimal` to an exact rational.
pub(crate) fn decimal_to_rational(number: rust_decimal::Decimal) -> BigRational {
    // Decimal's maximum scale is 28, so the denominator fits in u128.
    BigRational::new(number.mantissa().into(), 10_u128.pow(number.scale()).into())
}

/// Enforce the rational numerator/denominator bit-length bound.
pub(crate) fn checked_size(value: &BigRational, label: &str) -> Result<()> {
    const MAX_BITS: u64 = 16_384;
    if value.numer().bits().max(value.denom().bits()) > MAX_BITS {
        return Err(Error::invalid_input(format!(
            "{label} exact arithmetic exceeds its size limit"
        )));
    }
    Ok(())
}

/// Project an exact rational once to finite binary64, rejecting nonzero underflow
/// and rationals exceeding the attribution bit-length bound.
pub(crate) fn project_f64(number: &BigRational, label: &str) -> Result<f64> {
    checked_size(number, label)?;
    rational_to_f64(number).map_err(|_| {
        Error::invalid_input(format!("{label} output cannot be represented as binary64"))
    })
}

/// Require a valid date span and explicit reporting basis strings.
pub(crate) fn validate_period_config(
    label: &str,
    start: Date,
    end: Date,
    basis: &FiReportingBasis,
) -> Result<()> {
    if start >= end {
        return Err(Error::invalid_input(format!(
            "{label} closing date ({end}) must be strictly after opening date ({start})"
        )));
    }
    if [
        &basis.portfolio_series_id,
        &basis.benchmark_series_id,
        &basis.return_policy,
        &basis.valuation,
        &basis.fx,
        &basis.fees,
    ]
    .iter()
    .any(|field| field.trim().is_empty())
    {
        return Err(Error::invalid_input(format!(
            "{label} reporting bases must be explicit and nonblank"
        )));
    }
    Ok(())
}

/// Require chronological, contiguous intervals matching series identity,
/// reporting currency, and reporting basis.
pub(crate) fn validate_contiguous_periods<'a>(
    label: &str,
    periods: impl IntoIterator<Item = (Date, Date, Currency, &'a FiReportingBasis)>,
) -> Result<()> {
    let mut iter = periods.into_iter();
    let Some((first_start, first_end, first_currency, first_basis)) = iter.next() else {
        return Err(Error::invalid_input(format!(
            "{label} Carino linking requires at least one period"
        )));
    };
    validate_period_config(label, first_start, first_end, first_basis)?;
    let mut previous_end = first_end;
    for (start, end, currency, basis) in iter {
        validate_period_config(label, start, end, basis)?;
        if start != previous_end {
            return Err(Error::invalid_input(format!(
                "{label} Carino periods must be chronological and contiguous"
            )));
        }
        if currency != first_currency || basis != first_basis {
            return Err(Error::invalid_input(format!(
                "{label} Carino periods require the same series, currency and reporting basis"
            )));
        }
        previous_end = end;
    }
    Ok(())
}

/// Fail closed on a bucket that is present on a side but nets to zero, or to a
/// weight that is numerically near zero relative to its own gross weight.
pub(crate) fn check_net_weight(
    kind: &str,
    name: &str,
    weight: f64,
    abs_weight: f64,
    side_name: &str,
) -> Result<()> {
    if abs_weight > 0.0 && weight.abs() <= NET_WEIGHT_RELATIVE_TOLERANCE * abs_weight {
        return Err(Error::invalid_input(format!(
            "{side_name} {kind} '{name}' has offsetting positions netting to a weight \
             ({weight}) that is zero, or numerically near zero, relative to its gross weight \
             ({abs_weight}): a {kind} whose |net weight| does not exceed \
             {NET_WEIGHT_RELATIVE_TOLERANCE} times its gross weight cannot be attributed \
             because its per-unit rate (weighted contribution / weight) is undefined or \
             numerically explosive. Split the offsetting positions into distinct {kind}s, or \
             net them into a single position with a net weight well clear of that relative \
             bound."
        )));
    }
    Ok(())
}

/// Exact single-period inputs to [`carino_link_exact`].
pub(crate) struct CarinoExactPeriod<const N: usize> {
    pub(crate) portfolio_return: BigRational,
    pub(crate) benchmark_return: BigRational,
    pub(crate) rows: Vec<[BigRational; N]>,
}

/// Projected Carino-linked effects and exact-summed total for a single row.
pub(crate) struct CarinoLinkedRow<const N: usize> {
    pub(crate) effects: [f64; N],
    pub(crate) total: f64,
}

/// Projected Carino-linked outputs from [`carino_link_exact`].
pub(crate) struct CarinoLinkedExact<const N: usize> {
    pub(crate) portfolio_return_compounded: f64,
    pub(crate) benchmark_return_compounded: f64,
    pub(crate) active_return_compounded: f64,
    pub(crate) rows: Vec<CarinoLinkedRow<N>>,
    pub(crate) totals: [f64; N],
}

/// Projected Carino-linked horizon totals and compounded returns from
/// [`carino_link_totals_exact`], for callers that do not publish per-row outputs.
pub(crate) struct CarinoLinkedTotals<const N: usize> {
    pub(crate) portfolio_return_compounded: f64,
    pub(crate) benchmark_return_compounded: f64,
    pub(crate) active_return_compounded: f64,
    pub(crate) totals: [f64; N],
}

struct CarinoReconciledExact<const N: usize> {
    portfolio_growth: BigRational,
    benchmark_growth: BigRational,
    active: BigRational,
    acc: Vec<[BigRational; N]>,
    totals_exact: [BigRational; N],
}

/// Evaluate exact Carino logarithmic secant `(ln a - ln b) / (a - b)` for
/// strictly positive growth factors `a, b`, returning exact `1 / a` when `a == b`.
fn carino_exact_secant(label: &str, a: &BigRational, b: &BigRational) -> Result<BigRational> {
    if !a.is_positive() || !b.is_positive() {
        return Err(Error::invalid_input(format!(
            "{label} Carino requires strictly positive growth in each interval"
        )));
    }
    if a == b {
        return Ok(a.recip());
    }
    let (low, high) = if a < b { (a, b) } else { (b, a) };
    let gap = high - low;
    let relative = (&gap / high)
        .to_f64()
        .ok_or_else(|| Error::invalid_input("Carino relative growth gap is unrepresentable"))?;
    if relative < 0.5 {
        let log_ratio = if relative == 0.0 {
            1.0
        } else {
            -elementary::log1p(-relative) / relative
        };
        return Ok(exact_f64(log_ratio, label, "Carino log1p coefficient")? / high);
    }

    // Evaluate ln(high / low) via binary normalization so huge/tiny ratios stay in range.
    let ratio = high / low;
    checked_size(&ratio, label)?;
    let exponent = ratio.numer().bits().saturating_sub(ratio.denom().bits()) as usize;
    let mantissa = BigRational::new(ratio.numer().clone(), ratio.denom() << exponent);
    let ln_ratio = elementary::log(project_f64(&mantissa, label)?)
        + (exponent as f64) * std::f64::consts::LN_2;
    Ok(exact_f64(ln_ratio, label, "Carino log coefficient")? / gap)
}

fn accumulate_and_reconcile_carino<const N: usize>(
    label: &str,
    periods: &[CarinoExactPeriod<N>],
) -> Result<CarinoReconciledExact<N>> {
    let Some(first) = periods.first() else {
        return Err(Error::invalid_input(format!(
            "{label} Carino linking requires at least one period"
        )));
    };
    let row_count = first.rows.len();
    let mut portfolio_growth = BigRational::one();
    let mut benchmark_growth = BigRational::one();
    let mut checked = Vec::with_capacity(periods.len());

    for (index, period) in periods.iter().enumerate() {
        if period.rows.len() != row_count {
            return Err(Error::invalid_input(format!(
                "{label} Carino linking requires matching row count in period {index} (expected {row_count}, got {})",
                period.rows.len()
            )));
        }
        let rp_growth = BigRational::one() + &period.portfolio_return;
        let rb_growth = BigRational::one() + &period.benchmark_return;
        let coefficient = carino_exact_secant(label, &rp_growth, &rb_growth)?;
        let period_active = &rp_growth - &rb_growth;
        portfolio_growth *= rp_growth;
        benchmark_growth *= rb_growth;
        checked_size(&portfolio_growth, label)?;
        checked_size(&benchmark_growth, label)?;
        checked.push((coefficient, period_active, &period.rows));
    }

    let horizon = carino_exact_secant(label, &portfolio_growth, &benchmark_growth)?;
    let active = &portfolio_growth - &benchmark_growth;

    let mut acc: Vec<[BigRational; N]> = (0..row_count)
        .map(|_| std::array::from_fn(|_| BigRational::zero()))
        .collect();
    let mut period_active_magnitude = BigRational::zero();

    for (coefficient, period_active, rows) in checked {
        let scale = coefficient / &horizon;
        period_active_magnitude += (period_active * &scale).abs();
        checked_size(&period_active_magnitude, label)?;
        for (row_acc, period_row) in acc.iter_mut().zip(rows.iter()) {
            for (aggregate, effect) in row_acc.iter_mut().zip(period_row.iter()) {
                *aggregate += effect * &scale;
                checked_size(aggregate, label)?;
            }
        }
    }

    let mut totals_exact: [BigRational; N] = std::array::from_fn(|_| BigRational::zero());
    for row_effects in &acc {
        for (total, effect) in totals_exact.iter_mut().zip(row_effects.iter()) {
            *total += effect;
            checked_size(total, label)?;
        }
    }

    let reconstructed = totals_exact.iter().sum::<BigRational>();
    let error = (&reconstructed - &active).abs();
    let scale = period_active_magnitude.max(active.abs());
    let env = exact_f64(32.0 * f64::EPSILON, label, "Carino log rounding envelope")?;
    if error > scale * env {
        return Err(Error::invalid_input(format!(
            "{label} Carino effects do not reconcile to compounded active return"
        )));
    }

    Ok(CarinoReconciledExact {
        portfolio_growth,
        benchmark_growth,
        active,
        acc,
        totals_exact,
    })
}

fn project_carino_totals<const N: usize>(
    label: &str,
    portfolio_growth: &BigRational,
    benchmark_growth: &BigRational,
    active: &BigRational,
    totals_exact: &[BigRational; N],
) -> Result<CarinoLinkedTotals<N>> {
    let mut projected_totals = [0.0; N];
    for (dst, total) in projected_totals.iter_mut().zip(totals_exact.iter()) {
        *dst = project_f64(total, label)?;
    }

    Ok(CarinoLinkedTotals {
        portfolio_return_compounded: project_f64(&(portfolio_growth - BigRational::one()), label)?,
        benchmark_return_compounded: project_f64(&(benchmark_growth - BigRational::one()), label)?,
        active_return_compounded: project_f64(active, label)?,
        totals: projected_totals,
    })
}

/// Link verified single-period exact returns and effects across a horizon,
/// projecting both per-row effects/totals and horizon column totals.
pub(crate) fn carino_link_exact<const N: usize>(
    label: &str,
    periods: &[CarinoExactPeriod<N>],
) -> Result<CarinoLinkedExact<N>> {
    let reconciled = accumulate_and_reconcile_carino(label, periods)?;

    let mut projected_rows = Vec::with_capacity(reconciled.acc.len());
    for row_effects in &reconciled.acc {
        let mut row_total = BigRational::zero();
        for effect in row_effects {
            row_total += effect;
            checked_size(&row_total, label)?;
        }
        let mut effects = [0.0; N];
        for (dst, effect) in effects.iter_mut().zip(row_effects.iter()) {
            *dst = project_f64(effect, label)?;
        }
        projected_rows.push(CarinoLinkedRow {
            effects,
            total: project_f64(&row_total, label)?,
        });
    }

    let linked_totals = project_carino_totals(
        label,
        &reconciled.portfolio_growth,
        &reconciled.benchmark_growth,
        &reconciled.active,
        &reconciled.totals_exact,
    )?;

    Ok(CarinoLinkedExact {
        portfolio_return_compounded: linked_totals.portfolio_return_compounded,
        benchmark_return_compounded: linked_totals.benchmark_return_compounded,
        active_return_compounded: linked_totals.active_return_compounded,
        rows: projected_rows,
        totals: linked_totals.totals,
    })
}

/// Link verified single-period exact returns and horizon totals without
/// computing or projecting per-row outputs.
pub(crate) fn carino_link_totals_exact<const N: usize>(
    label: &str,
    periods: &[CarinoExactPeriod<N>],
) -> Result<CarinoLinkedTotals<N>> {
    let reconciled = accumulate_and_reconcile_carino(label, periods)?;
    project_carino_totals(
        label,
        &reconciled.portfolio_growth,
        &reconciled.benchmark_growth,
        &reconciled.active,
        &reconciled.totals_exact,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pow2(exp: i32) -> BigRational {
        BigRational::from_integer(2.into()).pow(exp)
    }

    #[test]
    fn project_f64_matches_ieee754_boundaries_and_enforces_size_limit() {
        let zero = project_f64(&BigRational::zero(), "Test").expect("zero projects");
        assert_eq!(zero, 0.0);
        assert!(zero.is_sign_positive());

        assert_eq!(
            project_f64(&BigRational::new(3.into(), 2.into()), "Test").expect("3/2"),
            1.5
        );
        assert_eq!(
            project_f64(&BigRational::new((-5).into(), 4.into()), "Test").expect("-5/4"),
            -1.25
        );

        // Tie-to-even midpoints at 1.0 + (2k + 1) * 2^-53.
        let half_ulp = BigRational::one() + pow2(-53);
        assert_eq!(
            project_f64(&half_ulp, "Test").expect("tie to even down"),
            1.0
        );
        let three_half_ulp = BigRational::one() + BigRational::from_integer(3.into()) * pow2(-53);
        assert_eq!(
            project_f64(&three_half_ulp, "Test").expect("tie to even up"),
            1.0 + 2.0_f64.powi(-51)
        );

        // Minimum positive and negative subnormals (±2^-1074).
        let min_sub = pow2(-1074);
        assert_eq!(
            project_f64(&min_sub, "Test").expect("min positive subnormal"),
            f64::from_bits(1)
        );
        assert_eq!(
            project_f64(&(-&min_sub), "Test").expect("min negative subnormal"),
            -f64::from_bits(1)
        );

        // Nonzero underflow (±2^-1075) must be rejected as binary64 unrepresentable.
        let underflow = pow2(-1075);
        for value in [underflow.clone(), -underflow] {
            let err = project_f64(&value, "CarinoTest").expect_err("nonzero underflow must fail");
            assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");
            let msg = err.to_string();
            assert!(
                msg.contains("CarinoTest") && msg.contains("binary64"),
                "{msg}"
            );
        }

        // Overflow (2^1024) must be rejected as binary64 unrepresentable.
        let overflow = pow2(1024);
        let err = project_f64(&overflow, "CarinoTest").expect_err("overflow must fail");
        assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");
        let msg = err.to_string();
        assert!(
            msg.contains("CarinoTest") && msg.contains("binary64"),
            "{msg}"
        );

        // Bit-length bound (> 16,384 bits) must run before rational_to_f64 even
        // when the rational has magnitude ~1.0.
        let huge_bits = BigRational::one() + pow2(-16_385);
        let err = project_f64(&huge_bits, "CarinoTest").expect_err("size limit must fail");
        assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");
        assert!(err.to_string().contains("size limit"), "{err}");
    }
}
