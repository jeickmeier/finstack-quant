//! Joint fit of short cash and forward quotes to a smooth forward curve.

use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ShortRatePeriod};
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::validation::require_with;
use finstack_quant_core::{Error, Result};
use nalgebra::{DMatrix, DVector};

// Limit the dense LU matrix to 2 MiB and bound cubic work on external inputs.
const MAX_PERIODS: usize = 512;

/// Fit a piecewise quadratic forward curve and check every shifted quote.
///
/// # Arguments
///
/// * `source` - Supplies the curve identifier and base date for the ACT/365F clock.
/// * `periods` - One to 512 simple ACT/360 quotes in strictly increasing maturity
///   order. Accruals may overlap and may start between quoted maturities.
/// * `shift` - Parallel additive rate shift in decimal units (0.0001 for one bp).
pub(super) fn strip(
    source: &DiscountCurve,
    periods: &[ShortRatePeriod],
    shift: f64,
) -> Result<DiscountCurve> {
    let n = periods.len();
    require_with((1..=MAX_PERIODS).contains(&n), || {
        format!("short rate strip requires 1 to {MAX_PERIODS} periods, got {n}")
    })?;
    let base = source.base_date();
    let mut points = Vec::with_capacity(n);
    let mut growth = DVector::zeros(n);
    let mut last_end = base;
    for (target, period) in growth.iter_mut().zip(periods) {
        require_with(
            period.start >= base && period.start < period.end && period.end > last_end,
            || {
                format!(
                    "invalid or unordered short rate period {} to {}",
                    period.start, period.end
                )
            },
        )?;
        let accrual =
            DayCount::Act360.year_fraction(period.start, period.end, DayCountContext::default())?;
        *target = -Compounding::Simple
            .df_from_rate(period.rate + shift, accrual)?
            .ln();
        points.push((period.end, 1.0));
        last_end = period.end;
    }

    let build = |pillars: &[(Date, f64)]| {
        DiscountCurve::from_dates(
            source.id().clone(),
            base,
            pillars,
            DayCount::Act365F,
            InterpStyle::PiecewiseQuadraticForward,
            ExtrapolationPolicy::Error,
            None,
        )
    };

    // L = -log(DF) is a spline linear in its pillar values. Each row solves
    // L(end) - L(start) = log(1 + r * accrual). The end is a pillar, so its
    // weight is one. Evaluate the same spline on unit vectors for the starts.
    let mut weights = DMatrix::<f64>::identity(n, n);
    for (column, mut coefficients) in weights.column_iter_mut().enumerate() {
        points[column].1 = (-1.0_f64).exp();
        let probe = build(&points)?;
        points[column].1 = 1.0;
        for (weight, period) in coefficients.iter_mut().zip(periods) {
            *weight += probe.df_on_date(period.start)?.ln();
        }
    }
    let losses = weights.lu().solve(&growth).ok_or_else(|| {
        Error::Validation(format!("singular short rate strip for {}", source.id()))
    })?;
    for ((_, factor), loss) in points.iter_mut().zip(losses.iter()) {
        *factor = (-loss).exp();
    }
    let curve = build(&points)?;
    for period in periods {
        let accrual =
            DayCount::Act360.year_fraction(period.start, period.end, DayCountContext::default())?;
        let df = curve.df_between_dates(period.start, period.end)?;
        let actual = Compounding::Simple.rate_from_df(df, accrual)?;
        let expected = period.rate + shift;
        // Allow for annualization of floating-point error on one-day accruals.
        require_with(
            (actual - expected).abs() <= 1e-12 * expected.abs().max(1.0),
            || {
                format!(
                    "{} short rate {} to {} repriced at {actual}, expected {expected}",
                    source.id(),
                    period.start,
                    period.end
                )
            },
        )?;
    }
    Ok(curve)
}
