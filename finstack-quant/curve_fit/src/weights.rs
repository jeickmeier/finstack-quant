//! Observation weights of one cohort.

use crate::spec::Weights;

/// The weight column of a cohort, summarized.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct WeightSummary {
    /// Sum of the weights as given.
    pub(crate) sum: f64,
    /// Kish effective sample size `(sum w)^2 / sum w^2`.
    pub(crate) effective_sample_size: f64,
}

/// Summarize strictly positive, finite weights, accumulating in row order.
///
/// The effective sample size is computed on weights divided by their
/// largest, so squaring cannot overflow; the ratio does not depend on that
/// scale.
pub(crate) fn summarize(weights: &[f64]) -> WeightSummary {
    let largest = weights.iter().copied().fold(0.0_f64, f64::max);
    if largest == 0.0 {
        return WeightSummary {
            sum: 0.0,
            effective_sample_size: 0.0,
        };
    }
    let mut sum = 0.0;
    let mut scaled_sum = 0.0;
    let mut scaled_squares = 0.0;
    for weight in weights {
        let scaled = weight / largest;
        sum += weight;
        scaled_sum += scaled;
        scaled_squares += scaled * scaled;
    }
    WeightSummary {
        sum,
        effective_sample_size: scaled_sum * scaled_sum / scaled_squares,
    }
}

/// The weights a cohort is fitted with: the column as given, or the column
/// rescaled to sum to the cohort's effective sample size.
pub(crate) fn fitting_weights(scheme: &Weights, raw: &[f64], summary: WeightSummary) -> Vec<f64> {
    match scheme {
        Weights::Raw { .. } => raw.to_vec(),
        Weights::EffectiveSampleSize { .. } => {
            let factor = summary.effective_sample_size / summary.sum;
            raw.iter().map(|weight| weight * factor).collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw() -> Weights {
        Weights::Raw { column: "w".into() }
    }

    fn effective() -> Weights {
        Weights::EffectiveSampleSize { column: "w".into() }
    }

    #[test]
    fn equal_weights_have_an_effective_sample_size_of_the_row_count() {
        let summary = summarize(&[2.5; 8]);
        assert!((summary.effective_sample_size - 8.0).abs() < 1e-12);
        assert!((summary.sum - 20.0).abs() < 1e-12);
    }

    #[test]
    fn the_effective_sample_size_is_the_kish_value() {
        let weights = [1.0, 2.0, 3.0, 4.0];
        let summary = summarize(&weights);
        // (1 + 2 + 3 + 4)^2 / (1 + 4 + 9 + 16)
        assert!((summary.effective_sample_size - 100.0 / 30.0).abs() < 1e-12);
    }

    #[test]
    fn the_effective_sample_size_does_not_depend_on_the_weight_scale() {
        let weights = [1.0, 2.0, 3.0, 4.0];
        let base = summarize(&weights).effective_sample_size;
        for scale in [1e-200, 1e-9, 1e9, 1e200] {
            let scaled: Vec<f64> = weights.iter().map(|weight| weight * scale).collect();
            let value = summarize(&scaled).effective_sample_size;
            assert!((value - base).abs() < 1e-12, "scale {scale}: {value}");
        }
    }

    #[test]
    fn raw_weights_are_untouched() {
        let weights = [0.5, 2.0, 7.25];
        let fitted = fitting_weights(&raw(), &weights, summarize(&weights));
        assert_eq!(fitted, weights);
    }

    #[test]
    fn effective_sample_size_weights_sum_to_the_kish_value_and_keep_their_ratios() {
        let weights = [1.0e6, 2.0e6, 3.0e6, 4.0e6];
        let summary = summarize(&weights);
        let fitted = fitting_weights(&effective(), &weights, summary);
        let total: f64 = fitted.iter().sum();
        assert!((total - 100.0 / 30.0).abs() < 1e-12);
        for (fitted, raw) in fitted.iter().zip(weights) {
            assert!((fitted / fitted_first(&weights, summary) - raw / 1.0e6).abs() < 1e-12);
        }
    }

    fn fitted_first(weights: &[f64], summary: WeightSummary) -> f64 {
        fitting_weights(&effective(), weights, summary)[0]
    }

    #[test]
    fn no_rows_summarize_to_zero() {
        let summary = summarize(&[]);
        assert_eq!(summary.sum, 0.0);
        assert_eq!(summary.effective_sample_size, 0.0);
    }
}
