//! Frozen multivariate continuation regression with an owner-selected schema.

use super::lsq::solve_full_rank;
use finstack_quant_core::math::{
    MAX_WORKSPACE_BYTES,
    scaled::{ScaledFloat, scaled_float_dot},
    stats::{CenterScale, mean},
};
use finstack_quant_core::{Error, Result};

/// Literal total degree of a complete polynomial basis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolynomialDegree {
    /// Training mean with no active coordinates.
    Intercept,
    /// Intercept and each active coordinate once.
    Linear,
    /// Include squares and all pairs.
    Quadratic,
    /// Include every total-degree-three term.
    Cubic,
}

impl TryFrom<usize> for PolynomialDegree {
    type Error = Error;
    fn try_from(value: usize) -> Result<Self> {
        match value {
            0 => Ok(Self::Intercept),
            1 => Ok(Self::Linear),
            2 => Ok(Self::Quadratic),
            3 => Ok(Self::Cubic),
            _ => Err(Error::Validation(
                "continuation degree must be 0 through 3".into(),
            )),
        }
    }
}

/// Immutable training transform, basis and scaled regression coefficients.
#[derive(Debug, Clone)]
pub struct StandardizedPolynomialPolicy<const N: usize> {
    scalers: [Option<CenterScale>; N],
    terms: Vec<BasisTerm>,
    columns: Vec<f64>,
    coefficients: Vec<f64>,
    response_scale: f64,
    rows: usize,
    rank_ratio: Option<f64>,
    rank_tolerance: f64,
    degree: PolynomialDegree,
}

fn allocate<T>(n: usize) -> Result<Vec<T>> {
    let mut result = Vec::new();
    result
        .try_reserve_exact(n)
        .map_err(|_| Error::Validation("continuation workspace allocation failed".into()))?;
    Ok(result)
}

impl<const N: usize> StandardizedPolynomialPolicy<N> {
    /// Fit one least-squares policy without changing the declared schema.
    ///
    /// # Arguments
    ///
    /// * `features` - Finite decision-time rows in the owner's ordered units.
    /// * `responses` - One signed future value per row in common response units.
    /// * `active` - Strictly increasing indices into each row. Empty only for an intercept.
    /// * `degree` - Literal total degree from zero through three.
    /// * `rank_tolerance` - Strict lower bound in (0,1) on the scaled singular value ratio.
    /// * `max_iterations` - Positive iteration limit for the bounded SVD.
    ///
    /// # Errors
    ///
    /// Rejects bad shapes, unresolved scales, constant selected coordinates,
    /// rank loss, insufficient rows and convergence or resource failure.
    pub fn fit(
        features: &[[f64; N]],
        responses: &[f64],
        active: &[usize],
        degree: PolynomialDegree,
        rank_tolerance: f64,
        max_iterations: usize,
    ) -> Result<Self> {
        let n = features.len();
        if n == 0
            || responses.len() != n
            || active.iter().any(|&i| i >= N)
            || active.windows(2).any(|w| w[0] >= w[1])
            || active.is_empty() != (degree == PolynomialDegree::Intercept)
            || !(rank_tolerance > 0. && rank_tolerance < 1.)
            || max_iterations == 0
            || features
                .iter()
                .flatten()
                .chain(responses)
                .any(|x| !x.is_finite())
        {
            return Err(Error::Validation(
                "invalid continuation data, schema or SVD controls".into(),
            ));
        }
        let overflow =
            || Error::Validation("continuation fit exceeds workspace or has too few rows".into());
        let mut p = 1usize;
        for d in 1..=degree as usize {
            p = p
                .checked_mul(active.len().checked_add(d).ok_or_else(overflow)?)
                .ok_or_else(overflow)?
                / d;
        }
        if n < p || p > MAX_WORKSPACE_BYTES / size_of::<f64>() {
            return Err(overflow());
        }
        // Live X|y, column scratch, thin QR, SVD work and retained transforms.
        let bytes = (n as u128) * (p as u128 + 2) * 8
            + (p as u128) * (p as u128) * 128
            + (p as u128) * (size_of::<BasisTerm>() + 2 * size_of::<f64>()) as u128
            + size_of::<Self>() as u128;
        if bytes > MAX_WORKSPACE_BYTES as u128 {
            return Err(overflow());
        }
        let mut terms = allocate(p)?;
        terms.push(BasisTerm::Constant);
        terms.extend(active.iter().copied().map(BasisTerm::Linear));
        if matches!(
            degree,
            PolynomialDegree::Quadratic | PolynomialDegree::Cubic
        ) {
            terms.extend(active.iter().copied().map(BasisTerm::Square));
            for (pos, &i) in active.iter().enumerate() {
                for &j in &active[pos + 1..] {
                    terms.push(BasisTerm::Interaction(i, j));
                }
            }
        }
        if degree == PolynomialDegree::Cubic {
            terms.extend(active.iter().copied().map(BasisTerm::Cube));
            for &i in active {
                for &j in active {
                    if i != j {
                        terms.push(BasisTerm::SquareLinear(i, j));
                    }
                }
            }
            for (pos, &i) in active.iter().enumerate() {
                for (offset, &j) in active[pos + 1..].iter().enumerate() {
                    for &k in &active[pos + offset + 2..] {
                        terms.push(BasisTerm::TripleInteraction(i, j, k));
                    }
                }
            }
        }
        let mut scalers = std::array::from_fn(|_| None);
        if p == 1 {
            let value = mean(responses)?.ok_or_else(overflow)?;
            let mut columns = allocate(1)?;
            let mut coefficients = allocate(1)?;
            columns.push(1.);
            coefficients.push(value);
            return Ok(Self {
                scalers,
                terms,
                columns,
                coefficients,
                response_scale: 1.,
                rows: n,
                rank_ratio: None,
                rank_tolerance,
                degree,
            });
        }
        let mut col = allocate(n)?;
        for &i in active {
            col.clear();
            col.extend(features.iter().map(|row| row[i]));
            let scale = CenterScale::fit(&col)?;
            if scale.is_constant() {
                return Err(Error::Validation(format!(
                    "constant active continuation feature {i}"
                )));
            }
            scalers[i] = Some(scale);
        }
        let mut columns = allocate(p)?;
        columns.resize(p, 0.0_f64);
        let mut data = allocate(n * (p + 1))?;
        data.resize(n * p, 0.);
        for (i, row) in features.iter().enumerate() {
            let z = standardize(row, &scalers)?;
            for (j, term) in terms.iter().enumerate() {
                let value = term.evaluate(&z).checked_value()?;
                data[j * n + i] = value;
                columns[j] = columns[j].max(value.abs());
            }
        }
        for (column, &scale) in data.chunks_exact_mut(n).zip(&columns) {
            if scale == 0. {
                return Err(Error::Validation("zero continuation column".into()));
            }
            for x in column {
                *x = normalize(*x, scale)?;
            }
        }
        let response_scale = responses.iter().map(|v| v.abs()).fold(0., f64::max);
        for &y in responses {
            data.push(if response_scale == 0. {
                0.
            } else {
                normalize(y, response_scale)?
            });
        }
        let (coefficients, ratio) =
            solve_full_rank(&mut data, n, p, rank_tolerance, max_iterations)?;
        Ok(Self {
            scalers,
            terms,
            columns,
            coefficients,
            response_scale,
            rows: n,
            rank_ratio: Some(ratio),
            rank_tolerance,
            degree,
        })
    }

    /// Predict in training response units using the frozen regression.
    ///
    /// # Arguments
    ///
    /// * `features` - Finite decision-time coordinates in the same order and units as training.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite coordinates and unrepresentable predictions.
    pub fn predict(&self, features: &[f64; N]) -> Result<f64> {
        let z = standardize(features, &self.scalers)?;
        let mut row = allocate(self.terms.len())?;
        row.extend(
            self.terms
                .iter()
                .zip(&self.columns)
                .map(|(term, &scale)| term.evaluate(&z).div_scaled(ScaledFloat::new(scale))),
        );
        scaled_float_dot(&self.coefficients, &row)?
            .mul_scaled(ScaledFloat::new(self.response_scale))
            .checked_value()
    }

    /// Number of columns, including the intercept.
    pub fn num_terms(&self) -> usize {
        self.terms.len()
    }
    /// Equal-weight training legs.
    pub fn rows(&self) -> usize {
        self.rows
    }
    /// Selected total degree.
    pub fn degree(&self) -> PolynomialDegree {
        self.degree
    }
    /// Relative rank threshold supplied by the owner.
    pub fn rank_tolerance(&self) -> f64 {
        self.rank_tolerance
    }
    /// Ratio of smallest to largest singular value, absent for a training mean.
    pub fn rank_ratio(&self) -> Option<f64> {
        self.rank_ratio
    }
    /// Allocation retained by the frozen policy, excluding inline fields.
    pub fn heap_bytes(&self) -> usize {
        self.terms.capacity() * size_of::<BasisTerm>()
            + (self.columns.capacity() + self.coefficients.capacity()) * size_of::<f64>()
    }
}

fn normalize(value: f64, scale: f64) -> Result<f64> {
    let out = value / scale;
    if !out.is_finite() || (out == 0. && value != 0.) {
        return Err(Error::Validation(
            "unrepresentable normalized continuation entry".into(),
        ));
    }
    Ok(out)
}

fn standardize<const N: usize>(
    row: &[f64; N],
    scalers: &[Option<CenterScale>; N],
) -> Result<[ScaledFloat; N]> {
    let mut out = [ScaledFloat::new(0.); N];
    for (i, &value) in row.iter().enumerate() {
        if !value.is_finite() {
            return Err(Error::Validation(
                "nonfinite continuation coordinate".into(),
            ));
        }
        if let Some(cs) = &scalers[i] {
            let sd = cs
                .sample_std_scaled()
                .ok_or_else(|| Error::Validation("undefined continuation spread".into()))?;
            let difference =
                ScaledFloat::new(value).add_scaled(ScaledFloat::new(cs.origin()).neg_scaled());
            let centered =
                difference.add_scaled(ScaledFloat::normalize(-cs.mean_scaled(), cs.exponent()));
            out[i] = centered.div_scaled(ScaledFloat::normalize(sd, cs.exponent()));
        }
    }
    Ok(out)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BasisTerm {
    Constant,
    Linear(usize),
    Square(usize),
    Interaction(usize, usize),
    Cube(usize),
    SquareLinear(usize, usize),
    TripleInteraction(usize, usize, usize),
}

impl BasisTerm {
    fn evaluate<const N: usize>(&self, x: &[ScaledFloat; N]) -> ScaledFloat {
        match *self {
            Self::Constant => ScaledFloat::new(1.),
            Self::Linear(i) => x[i],
            Self::Square(i) => x[i].mul_scaled(x[i]),
            Self::Interaction(i, j) => x[i].mul_scaled(x[j]),
            Self::Cube(i) => x[i].mul_scaled(x[i]).mul_scaled(x[i]),
            Self::SquareLinear(i, j) => x[i].mul_scaled(x[i]).mul_scaled(x[j]),
            Self::TripleInteraction(i, j, k) => x[i].mul_scaled(x[j]).mul_scaled(x[k]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quadratic_policy_recovers_interactions_on_declared_dimensions() {
        // Exact rational evaluation on the 7-by-7 grid, with coefficients
        // 4 (intercept), 2, -3, 1/2 (first square) and 5/4 (interaction).
        let samples: Vec<([f64; 3], f64)> =
            serde_json::from_str(include_str!("references/quadratic.json")).unwrap();
        assert_eq!(samples.len(), 49);
        let (features, responses): (Vec<_>, Vec<_>) = samples.into_iter().unzip();
        let policy = StandardizedPolynomialPolicy::fit(
            &features,
            &responses,
            &[0, 1],
            PolynomialDegree::Quadratic,
            1e-10,
            100,
        )
        .expect("quadratic policy");
        // Two active dimensions: intercept + 2 linear + 2 squares + interaction.
        assert_eq!(policy.num_terms(), 6);
        let actual = policy.predict(&[0.7, -0.4, 7.0]).expect("prediction");
        let expected = 6.495;
        assert!((actual - expected).abs() < 1.0e-10);
    }

    #[test]
    fn cubic_policy_recovers_total_degree_three_surface() {
        // Offline rational data on the 5-by-5-by-5 grid. The cubic terms
        // x²y, yz², xyz and z³ have coefficients 0.7, -0.4, 1.1 and 0.3.
        let samples: Vec<([f64; 3], f64)> =
            serde_json::from_str(include_str!("references/cubic.json")).unwrap();
        assert_eq!(samples.len(), 125);
        let (features, responses): (Vec<_>, Vec<_>) = samples.into_iter().unzip();
        let policy = StandardizedPolynomialPolicy::fit(
            &features,
            &responses,
            &[0, 1, 2],
            PolynomialDegree::Cubic,
            1e-10,
            100,
        )
        .expect("cubic policy");
        // C(3 + 3, 3) total monomials of degree <= 3.
        assert_eq!(policy.num_terms(), 20);
        let [x, y, z] = [0.35, -0.22, 0.41];
        let expected = 2.5443771;
        let actual = policy.predict(&[x, y, z]).expect("prediction");
        assert!((actual - expected).abs() < 1.0e-10);
    }

    #[test]
    fn sparse_and_rank_deficient_fits_never_change_the_schema() {
        let features = [[-2.0, -1.0], [-1.0, 1.0], [0.0, -1.0], [1.0, 1.0]];
        let responses = [0.0, -4.0, 4.0, 0.0];
        assert!(
            StandardizedPolynomialPolicy::fit(
                &features,
                &responses,
                &[0, 1],
                PolynomialDegree::Cubic,
                1e-10,
                100
            )
            .is_err()
        );
        let linear = StandardizedPolynomialPolicy::fit(
            &features,
            &responses,
            &[0, 1],
            PolynomialDegree::Linear,
            1e-10,
            100,
        )
        .unwrap();
        assert!((linear.predict(&[2.0, 0.5]).unwrap() - 3.5).abs() < 1e-10);
        // Record 24. The square is collinear with the intercept even with zero y.
        let binary = [
            [-1.],
            [1.],
            [-1.],
            [1.],
            [-1.],
            [1.],
            [-1.],
            [1.],
            [-1.],
            [1.],
        ];
        assert!(
            StandardizedPolynomialPolicy::fit(
                &binary,
                &[0.; 10],
                &[0],
                PolynomialDegree::Quadratic,
                1e-10,
                100
            )
            .is_err()
        );
    }

    #[test]
    fn shifted_linear_fit_enforces_the_declared_singular_ratio() -> Result<()> {
        // Five exact levels offset from 10^15. The normalized design has
        // orthogonal columns of squared norms 5 and 2.5, hence ratio sqrt(1/2).
        let features = [
            [999_999_999_999_998.],
            [999_999_999_999_999.],
            [1_000_000_000_000_000.],
            [1_000_000_000_000_001.],
            [1_000_000_000_000_002.],
        ];
        let fit = StandardizedPolynomialPolicy::fit(
            &features,
            &[-4., -2., 0., 2., 4.],
            &[0],
            PolynomialDegree::Linear,
            0.70,
            100,
        )?;
        assert!((fit.rank_ratio().unwrap() - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-14);
        assert_eq!(fit.rows(), 5);
        assert!((fit.predict(&[1_000_000_000_000_003.])? - 6.).abs() < 1e-13);
        assert!(
            StandardizedPolynomialPolicy::fit(
                &features,
                &[0.; 5],
                &[0],
                PolynomialDegree::Linear,
                0.71,
                100
            )
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn intercept_must_be_explicit() {
        let features = [[1.0, 2.0]; 8];
        let responses = [2.0, 4.0, 3.0, 5.0, 1.0, 7.0, 6.0, 4.0];
        assert!(
            StandardizedPolynomialPolicy::fit(
                &features,
                &responses,
                &[0, 1],
                PolynomialDegree::Quadratic,
                1e-10,
                100
            )
            .is_err()
        );
        let policy = StandardizedPolynomialPolicy::fit(
            &features,
            &responses,
            &[],
            PolynomialDegree::Intercept,
            1e-10,
            100,
        )
        .unwrap();
        assert_eq!(policy.num_terms(), 1);
        assert_eq!(policy.rank_ratio(), None);
        assert_eq!(policy.predict(&[1., 2.]).unwrap(), 4.);
    }
}
