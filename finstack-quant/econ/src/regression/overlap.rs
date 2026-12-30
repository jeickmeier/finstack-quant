//! Score-overlap separation check shared across discrete-choice regression estimators.
//!
//! The check works on signed observations in score space. A positive balancing vector
//! rules out a separating direction even if a fit appears to have converged after
//! probabilities saturated.

use finstack_quant_core::math::stats::{DesignOptions, PreparedDesign};
use finstack_quant_core::{Error, Result};

/// Verify full score overlap by projecting the all-ones vector onto the
/// orthogonal complement of the supplied score columns without an intercept.
///
/// Uses Core residual-only projection so residual availability does not require
/// representable raw slopes. Rejects rank deficiency or any residual `<= 0.5`
/// with `Error::Validation(message)`, while propagating arithmetic failures.
pub(crate) fn require_score_overlap(scores: &[f64], width: usize, message: &str) -> Result<()> {
    if width == 0 || !scores.len().is_multiple_of(width) || scores.is_empty() {
        return Err(Error::Validation(message.into()));
    }
    crate::checks::check_finite(scores)?;
    let n = scores.len() / width;
    let design = match PreparedDesign::new(scores, n, width, None, DesignOptions::core_ols(false)) {
        Ok(prepared) => prepared,
        Err(Error::Validation(_)) => return Err(Error::Validation(message.into())),
        Err(other) => return Err(other),
    };
    let ones = vec![1.0; n];
    let projection = design.project_residuals(&ones)?;
    if projection.residuals.iter().any(|&r| !r.is_finite()) {
        return Err(Error::Computation(
            "Separation projection produced non-finite residual".into(),
        ));
    }
    if projection.residuals.iter().any(|&r| r <= 0.5) {
        return Err(Error::Validation(message.into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::require_score_overlap;
    use finstack_quant_core::Error;

    #[test]
    fn score_overlap_boundary_and_scale_invariance() {
        // Two observations projecting ones onto [1, 1] gives residual [0, 0] -> rejected.
        assert!(matches!(
            require_score_overlap(&[1.0, 1.0], 1, "separated"),
            Err(Error::Validation(_))
        ));

        // 1D score column S = [1, 0, 0]^T has orthogonal complement spanned by e2, e3;
        // projecting [1, 1, 1] onto S leaves [0, 1, 1], with minimum residual 0 <= 0.5.
        assert!(matches!(
            require_score_overlap(&[1.0, 0.0, 0.0], 1, "separated"),
            Err(Error::Validation(_))
        ));

        // Exact boundary r = [1.5, 0.5, 0.5, 0.5] for S = [1, -1, -1, -1] is rejected (requires > 0.5).
        let exact_half = [1.0, -1.0, -1.0, -1.0];
        assert!(matches!(
            require_score_overlap(&exact_half, 1, "separated"),
            Err(Error::Validation(_))
        ));
        // Shifting the positive entry up lowers S'1 / |S|^2 in magnitude so every residual > 0.5.
        let just_above = [1.0 + 1e-12, -1.0, -1.0, -1.0];
        assert!(require_score_overlap(&just_above, 1, "separated").is_ok());

        // Extreme column rescaling preserves decision without slope reconstruction overflow.
        for factor in [1e-200_f64, 1e200] {
            let scaled_ok: Vec<f64> = just_above.iter().map(|v| v * factor).collect();
            assert!(require_score_overlap(&scaled_ok, 1, "separated").is_ok());
            let scaled_bad: Vec<f64> = exact_half.iter().map(|v| v * factor).collect();
            assert!(matches!(
                require_score_overlap(&scaled_bad, 1, "separated"),
                Err(Error::Validation(_))
            ));
        }

        // Non-finite inputs return Error::Validation via check_finite.
        let err = require_score_overlap(&[f64::NAN, 1.0], 1, "separated").unwrap_err();
        assert!(matches!(err, Error::Validation(_)), "got {err:?}");
    }
}
