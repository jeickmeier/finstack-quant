use crate::series::transform::scaled_levels;
use finstack_quant_core::{
    Error, Result,
    math::stats::{mean, population_std},
};

// Center in units that keep both very large and very small input series usable.
// Likelihoods acquire a log-scale Jacobian when converted back to original units.
pub(crate) struct Standardized {
    pub(crate) values: Vec<f64>,
    pub(crate) location: f64,
    pub(crate) scale: f64,
}

impl Standardized {
    pub(crate) fn new(y: &[f64]) -> Result<Self> {
        if y.is_empty() || y.iter().any(|v| !v.is_finite()) {
            return Err(Error::Validation("Requires nonempty finite data".into()));
        }
        let (mut values, unit) = scaled_levels(y)?;
        let origin = values[0];
        for v in &mut values {
            *v -= origin;
        }
        let mean = mean(&values)?.unwrap_or_default();
        let sd = population_std(&values)?.unwrap_or_default();
        let scale = sd * unit;
        let location = (origin + mean) * unit;
        if !(scale > 0.0 && scale.is_finite() && location.is_finite()) {
            return Err(Error::Validation(
                "Requires representable location and positive dispersion".into(),
            ));
        }
        for v in &mut values {
            *v = (*v - mean) / sd;
        }
        Ok(Self {
            values,
            location,
            scale,
        })
    }
}
