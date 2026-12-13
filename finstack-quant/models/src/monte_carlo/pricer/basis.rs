//! Scalar basis functions for interest-rate exercise policies.

/// Basis functions used for LSMC regression.
pub trait BasisFunctions: Send + Sync {
    /// Number of basis functions.
    fn num_basis(&self) -> usize;

    /// Evaluate all basis functions at the given state value.
    ///
    /// # Arguments
    ///
    /// * `state` - Primary model coordinate, in the units used for training.
    /// * `out` - Caller-owned output slice with exactly `num_basis()` elements.
    fn evaluate(&self, state: f64, out: &mut [f64]);

    /// Evaluate basis functions with an optional auxiliary state variable.
    ///
    /// # Arguments
    ///
    /// * `state` - Primary model coordinate, in the units used for training.
    /// * `_aux` - Secondary coordinate, such as a swap annuity, ignored by scalar bases.
    /// * `out` - Caller-owned output slice with exactly `num_basis()` elements.
    fn evaluate_with_aux(&self, state: f64, _aux: Option<f64>, out: &mut [f64]) {
        self.evaluate(state, out);
    }
}

/// Polynomial basis: {1, x, x², ...}.
#[derive(Debug, Clone)]
pub struct PolynomialBasis {
    degree: usize,
}

impl PolynomialBasis {
    /// Create a nonconstant basis whose output fits a single slice.
    ///
    /// # Arguments
    /// * `degree` - Maximum polynomial degree, strictly positive.
    pub fn new(degree: usize) -> finstack_quant_core::Result<Self> {
        if degree == 0 || degree >= (isize::MAX as usize) / size_of::<f64>() {
            return Err(finstack_quant_core::Error::Validation(
                "degree must be positive and the basis must fit a slice".to_string(),
            ));
        }
        Ok(Self { degree })
    }
}

impl BasisFunctions for PolynomialBasis {
    fn num_basis(&self) -> usize {
        self.degree + 1
    }

    fn evaluate(&self, state: f64, out: &mut [f64]) {
        debug_assert_eq!(
            out.len(),
            self.num_basis(),
            "Buffer size mismatch: expected {}, got {}",
            self.num_basis(),
            out.len()
        );

        out[0] = 1.0;
        for i in 1..=self.degree {
            out[i] = out[i - 1] * state;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_unaddressable_output_without_limiting_rate_basis_degree_to_four() {
        for degree in [0, usize::MAX, (isize::MAX as usize) / size_of::<f64>()] {
            assert!(PolynomialBasis::new(degree).is_err());
        }
        let basis = PolynomialBasis::new(5).unwrap();
        let mut row = [0.; 6];
        basis.evaluate(2., &mut row);
        assert_eq!(row, [1., 2., 4., 8., 16., 32.]);
    }
}
