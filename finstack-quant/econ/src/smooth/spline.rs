//! Regression and penalized B-splines with separate linear controls.
use super::common::{check_xy, control_width, finite, invalid};
use finstack_quant_core::{
    Result,
    math::{stats::LeastSquares, summation::neumaier_sum},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Penalty added to the residual sum of squares on original response units.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum SplinePenalty {
    /// Ordinary least squares.
    None,
    /// Positive multiplier on squared spline coefficients.
    Ridge(f64),
    /// Positive multiplier on squared second differences of spline coefficients.
    Roughness(f64),
}

/// Clamped B-spline regression inputs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SplineSpec {
    /// Finite predictor values. The observed extrema define the boundary knots.
    pub x: Vec<f64>,
    /// Finite responses in predictor order.
    pub y: Vec<f64>,
    /// Nonempty finite prediction points within the observed predictor range.
    pub grid: Vec<f64>,
    /// Degree of each polynomial piece, one through five.
    pub degree: usize,
    /// Strictly increasing interior knots in x units, possibly empty.
    pub knots: Vec<f64>,
    /// Optional finite unpenalized linear controls in observation order, no constant.
    pub controls: Option<Vec<Vec<f64>>>,
    /// Prediction controls in grid order, required exactly when training controls are present.
    pub grid_controls: Option<Vec<Vec<f64>>>,
    /// Optional shrinkage or discrete roughness penalty.
    pub penalty: SplinePenalty,
}

/// B-spline evaluation with full basis and regression coefficients.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SplineFit {
    /// Original predictor grid.
    pub grid: Vec<f64>,
    /// Fitted responses in grid order, including supplied linear controls.
    pub fitted: Vec<f64>,
    /// Grid basis matrix without linear controls. Rows sum to one.
    pub basis: Vec<Vec<f64>>,
    /// Coefficients in increasing basis order followed by control coefficients.
    pub coefficients: Vec<f64>,
}

// Cox–de Boor recursion, using the right limit at internal knots and the
// left limit at the final endpoint. Empty knot spans contribute zero.
pub(crate) fn basis_at(x: f64, knots: &[f64], degree: usize) -> Result<Vec<f64>> {
    let size = knots.len() - degree - 1;
    let mut row = vec![0.; knots.len() - 1];
    if x >= knots[size] {
        row[size - 1] = 1.;
    } else {
        row[knots.partition_point(|&t| t <= x) - 1] = 1.;
        for d in 1..=degree {
            for i in 0..knots.len() - 1 - d {
                let left = knots[i + d] - knots[i];
                let right = knots[i + d + 1] - knots[i + 1];
                let a = if left > 0. {
                    row[i] * ((x - knots[i]) / left)
                } else {
                    0.
                };
                let b = if right > 0. {
                    row[i + 1] * ((knots[i + d + 1] - x) / right)
                } else {
                    0.
                };
                row[i] = finite(a + b)?;
            }
        }
    }
    row.truncate(size);
    Ok(row)
}

/// Fit clamped B-splines by least squares with optional penalty rows.
/// Boundary knots have multiplicity degree plus one. The complete basis
/// already includes the constant direction.
///
/// # Arguments
///
/// * `spec` - Predictor, response, interior knots, polynomial degree, penalty,
///   grid and any unpenalized control rows for fitting and prediction.
///
/// # Errors
///
/// Rejects nonfinite data, malformed knots or controls, extrapolation,
/// unsupported penalties, oversized work and rank-deficient systems.
pub fn spline(spec: &SplineSpec) -> Result<SplineFit> {
    check_xy(&spec.x, &spec.y)?;
    let n = spec.x.len();
    let m = spec.grid.len();
    let d = spec.degree;
    let k = control_width(spec.controls.as_deref(), n)?;
    if k != control_width(spec.grid_controls.as_deref(), m)? || m == 0 || !(1..=5).contains(&d) {
        return Err(invalid(
            "spline requires matching controls, nonempty grid and degree 1 to 5",
        ));
    }
    // A ridge penalty can make a redundant intercept appear identified by
    // shifting the whole constant term onto the unpenalized column.
    if let Some(controls) = &spec.controls {
        for j in 0..k {
            let (min, max) = controls
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), row| {
                    (lo.min(row[j]), hi.max(row[j]))
                });
            if min >= max {
                return Err(invalid("spline controls must exclude constant columns"));
            }
        }
    }
    let min = spec.x.iter().copied().fold(f64::INFINITY, f64::min);
    let max = spec.x.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    crate::check_finite(&spec.grid)?;
    crate::check_finite(&spec.knots)?;
    if min >= max
        || !(max - min).is_finite()
        || spec.grid.iter().any(|&x| x < min || x > max)
        || spec.knots.iter().any(|&t| t <= min || t >= max)
        || spec.knots.windows(2).any(|w| w[0] >= w[1])
    {
        return Err(invalid(
            "spline requires increasing interior knots and grid in the observed nonconstant range",
        ));
    }
    let size = d + 1 + spec.knots.len();
    let width = size + k;
    let (rows, penalty) = match spec.penalty {
        SplinePenalty::None => (0, 0.),
        SplinePenalty::Ridge(lambda) | SplinePenalty::Roughness(lambda)
            if !lambda.is_finite() || lambda <= 0. =>
        {
            return Err(invalid("spline penalty must be finite and positive"));
        }
        SplinePenalty::Ridge(lambda) => (size, lambda.sqrt()),
        SplinePenalty::Roughness(lambda) if size > 2 => (size - 2, lambda.sqrt()),
        SplinePenalty::Roughness(_) => {
            return Err(invalid(
                "second differences require at least three basis functions",
            ));
        }
    };
    let total = n + rows;
    crate::check_workspace(
        total
            .saturating_mul(width)
            .saturating_mul(10)
            .saturating_add(m.saturating_mul(width + 8)),
    )?;
    crate::check_work(
        total
            .saturating_mul(width.saturating_pow(2))
            .saturating_add(m.saturating_mul(width).saturating_mul(d)),
        "spline fit",
    )?;
    let mut knots = vec![min; d + 1];
    knots.extend_from_slice(&spec.knots);
    knots.extend(std::iter::repeat_n(max, d + 1));
    let mut design = Vec::with_capacity(total * width);
    for (i, &x) in spec.x.iter().enumerate() {
        design.extend(basis_at(x, &knots, d)?);
        if let Some(controls) = &spec.controls {
            design.extend_from_slice(&controls[i]);
        }
    }
    design.resize(total * width, 0.);
    for j in 0..rows {
        let start = (n + j) * width + j;
        design[start] = penalty;
        if matches!(spec.penalty, SplinePenalty::Roughness(_)) {
            design[start + 1] = -2. * penalty;
            design[start + 2] = penalty;
        }
    }
    let mut outcomes = spec.y.clone();
    outcomes.resize(total, 0.);
    let model = LeastSquares::fit(&design, width, &outcomes, false, None)?;
    let coefficients = model.coefficients().to_vec();
    let mut basis = Vec::with_capacity(m);
    let mut fitted = Vec::with_capacity(m);
    for (i, &x) in spec.grid.iter().enumerate() {
        let row = basis_at(x, &knots, d)?;
        let controls = spec
            .grid_controls
            .as_ref()
            .map_or(&[][..], |rows| rows[i].as_slice());
        fitted.push(finite(neumaier_sum(
            row.iter()
                .chain(controls)
                .zip(&coefficients)
                .map(|(x, b)| x * b),
        )?)?);
        basis.push(row);
    }
    Ok(SplineFit {
        grid: spec.grid.clone(),
        fitted,
        basis,
        coefficients,
    })
}
