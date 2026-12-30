//! Map extracted components back to observations on their original scale.
//! Only trend and irregular belong to the calendar- and seasonally adjusted series.
use super::{SeasonalComponents, SeasonalReconstructionSpec, SeasonalScale};
use finstack_quant_core::{Error, Result};

/// Recombine seasonal and calendar effects with an adjusted series.
///
/// # Arguments
///
/// * `spec` - Provide [`crate::SeasonalReconstructionSpec`] with nonempty finite
///   trend, seasonal and irregular arrays aligned to the same dates. For addition
///   use level units throughout. For multiplication supply positive trend levels and
///   positive, dimensionless factors. Omit calendar effects for a neutral adjustment
///   or provide one per date.
///
/// # Returns
///
/// One [`crate::SeasonalComponents`] with all arrays aligned to the trend.
/// The adjusted series combines trend and irregular. The original series
/// also includes the seasonal and calendar effects. An omitted calendar
/// becomes a vector of zeros for addition or ones for multiplication.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{SeasonalReconstructionSpec, SeasonalScale, seasonal_reconstruction};
///
/// let parts = seasonal_reconstruction(&SeasonalReconstructionSpec {
///     scale: SeasonalScale::Additive, trend: vec![20.], seasonal: vec![4.],
///     irregular: vec![-1.], calendar: None,
/// })?;
/// assert_eq!(parts.original, [23.]);
/// assert_eq!(parts.adjusted, [19.]);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects incompatible lengths, empty data, nonfinite inputs, nonpositive
/// multiplicative components and unrepresentable reconstructed levels.
///
/// # References
///
/// - U.S. Census Bureau (2017),
///   [X-13ARIMA-SEATS Reference Manual](https://www.census.gov/library/working-papers/2017/adrm/docx13ashtml.html).
///   Only the component identities are used here.
pub fn seasonal_reconstruction(spec: &SeasonalReconstructionSpec) -> Result<SeasonalComponents> {
    let n = spec.trend.len();
    let product = spec.scale == SeasonalScale::Multiplicative;
    crate::check_workspace(n.saturating_mul(8))?;
    let calendar = spec.calendar.as_deref();
    let valid =
        |x: &[f64]| x.len() == n && x.iter().all(|v| v.is_finite() && (!product || *v > 0.));
    if n == 0
        || !valid(&spec.trend)
        || !valid(&spec.seasonal)
        || !valid(&spec.irregular)
        || calendar.is_some_and(|x| !valid(x))
    {
        return Err(Error::Validation(
            "seasonal components must be finite, aligned and positive on multiplicative scales"
                .into(),
        ));
    }
    let calendar = calendar.map_or_else(|| vec![f64::from(product); n], <[f64]>::to_vec);
    let combine = |a: f64, b: f64| if product { a * b } else { a + b };
    let adjusted: Vec<_> = spec
        .trend
        .iter()
        .zip(&spec.irregular)
        .map(|(&t, &i)| combine(t, i))
        .collect();
    let original: Vec<_> = adjusted
        .iter()
        .zip(&spec.seasonal)
        .zip(&calendar)
        .map(|((&v, &s), &c)| combine(combine(v, s), c))
        .collect();
    if !valid(&adjusted) || !valid(&original) {
        return Err(Error::Computation(
            "seasonal reconstruction exceeds representable levels".into(),
        ));
    }
    Ok(SeasonalComponents {
        scale: spec.scale,
        trend: spec.trend.clone(),
        seasonal: spec.seasonal.clone(),
        irregular: spec.irregular.clone(),
        calendar,
        original,
        adjusted,
    })
}
