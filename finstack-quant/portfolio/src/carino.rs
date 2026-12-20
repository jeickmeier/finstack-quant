//! Exact Carino (1999) multi-period linking, rational arithmetic helpers,
//! and shared attribution metadata checks.

use crate::error::{Error, Result};
use crate::fi_attribution::FiReportingBasis;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::math::elementary;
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

/// Project an exact rational once to finite binary64, rejecting nonzero underflow.
pub(crate) fn project_f64(number: &BigRational, label: &str) -> Result<f64> {
    checked_size(number, label)?;
    number
        .to_f64()
        .filter(|output| output.is_finite() && (*output != 0.0 || number.is_zero()))
        .ok_or_else(|| {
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

/// Projected Carino-linked outputs from [`carino_link_exact`].
pub(crate) struct CarinoLinkedExact<const N: usize> {
    pub(crate) portfolio_return_compounded: f64,
    pub(crate) benchmark_return_compounded: f64,
    pub(crate) active_return_compounded: f64,
    pub(crate) rows: Vec<[f64; N]>,
    pub(crate) totals: [f64; N],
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

/// Link verified single-period exact returns and effects across a horizon.
pub(crate) fn carino_link_exact<const N: usize>(
    label: &str,
    periods: &[CarinoExactPeriod<N>],
) -> Result<CarinoLinkedExact<N>> {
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
    let mut projected_rows = Vec::with_capacity(row_count);
    for row_effects in &acc {
        for (total, effect) in totals_exact.iter_mut().zip(row_effects.iter()) {
            *total += effect;
            checked_size(total, label)?;
        }
        let mut projected_row = [0.0; N];
        for (dst, effect) in projected_row.iter_mut().zip(row_effects.iter()) {
            *dst = project_f64(effect, label)?;
        }
        projected_rows.push(projected_row);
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

    let mut projected_totals = [0.0; N];
    for (dst, total) in projected_totals.iter_mut().zip(totals_exact.iter()) {
        *dst = project_f64(total, label)?;
    }

    Ok(CarinoLinkedExact {
        portfolio_return_compounded: project_f64(&(portfolio_growth - BigRational::one()), label)?,
        benchmark_return_compounded: project_f64(&(benchmark_growth - BigRational::one()), label)?,
        active_return_compounded: project_f64(&active, label)?,
        rows: projected_rows,
        totals: projected_totals,
    })
}
