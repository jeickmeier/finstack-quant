use super::{SeasonalComponents, SeasonalReconstructionSpec, SeasonalScale};
use finstack_quant_core::{Error, Result};

/// Recombine seasonal and calendar effects with an adjusted series.
///
/// # Arguments
///
/// * `spec` - Aligned finite trend, seasonal, irregular and optional calendar
///   arrays. Supply level deviations for addition or positive factors for
///   multiplication. The trend always carries the original level units.
///
/// # Errors
///
/// Rejects incompatible lengths, empty data, nonfinite inputs, nonpositive
/// multiplicative components and unrepresentable reconstructed levels.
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
