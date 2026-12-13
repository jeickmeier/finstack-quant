//! The residual scale the Huber threshold is set from.

/// Consistency factor that makes the median absolute deviation estimate the
/// standard deviation of a normal sample.
const MAD_TO_SIGMA: f64 = 1.4826;

/// The weighted median: the smallest value at which the cumulative weight,
/// taken in ascending order of value with ties in row order, reaches half the
/// total weight.
///
/// `values` and `weights` are row-aligned, the values finite and the weights
/// positive. An empty input gives zero.
pub(crate) fn weighted_median(values: &[f64], weights: &[f64]) -> f64 {
    let mut order: Vec<usize> = (0..values.len()).collect();
    // A stable sort keeps tied values in row order.
    order.sort_by(|left, right| values[*left].total_cmp(&values[*right]));
    // The total is accumulated in the same order as the running sum, so the
    // last running sum equals it exactly and the search always ends.
    let total: f64 = order.iter().map(|row| weights[*row]).sum();
    let half = 0.5 * total;
    let mut running = 0.0;
    for row in order {
        running += weights[row];
        if running >= half {
            return values[row];
        }
    }
    0.0
}

/// The residual scale: 1.4826 times the weighted median of `|r - m|`, with
/// `m` the weighted median of the residuals.
///
/// `weights` are the cohort's observation weights, never the robustness
/// weights, so the scale does not shrink as outliers are downweighted.
pub(crate) fn residual_scale(residuals: &[f64], weights: &[f64]) -> f64 {
    let center = weighted_median(residuals, weights);
    let deviations: Vec<f64> = residuals
        .iter()
        .map(|residual| (residual - center).abs())
        .collect();
    MAD_TO_SIGMA * weighted_median(&deviations, weights)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_weights_give_the_lower_median() {
        assert_eq!(weighted_median(&[5.0, 1.0, 3.0], &[1.0; 3]), 3.0);
        // With an even count the cumulative weight reaches half at the lower
        // of the two middle values.
        assert_eq!(weighted_median(&[4.0, 1.0, 3.0, 2.0], &[1.0; 4]), 2.0);
    }

    #[test]
    fn the_weighted_median_follows_the_cumulative_weight() {
        let values = [10.0, 20.0, 30.0, 40.0];
        // Cumulative weight in ascending order: 1, 2, 7, 8 of a total of 8;
        // half the total is first reached at 30.
        assert_eq!(weighted_median(&values, &[1.0, 1.0, 5.0, 1.0]), 30.0);
        // Cumulative: 4, 5, 6, 8; half the total (4) is reached at 10.
        assert_eq!(weighted_median(&values, &[4.0, 1.0, 1.0, 2.0]), 10.0);
    }

    #[test]
    fn row_order_does_not_change_a_median_of_distinct_values() {
        let forward = weighted_median(&[1.0, 2.0, 3.0, 4.0, 5.0], &[1.0, 2.0, 1.0, 2.0, 1.0]);
        let shuffled = weighted_median(&[4.0, 1.0, 5.0, 3.0, 2.0], &[2.0, 1.0, 1.0, 1.0, 2.0]);
        assert_eq!(forward, shuffled);
        assert_eq!(forward, 3.0);
    }

    #[test]
    fn an_empty_input_has_a_median_of_zero() {
        assert_eq!(weighted_median(&[], &[]), 0.0);
        assert_eq!(residual_scale(&[], &[]), 0.0);
    }

    #[test]
    fn the_scale_equals_a_hand_computed_weighted_mad() {
        let residuals = [-3.0, -1.0, 0.5, 2.0, 10.0];
        let weights = [1.0, 2.0, 2.0, 1.0, 1.0];
        // Cumulative weight over the sorted residuals: 1, 3, 5, 6, 7 of 7;
        // half (3.5) is reached at 0.5, the center.
        // Deviations from 0.5: 3.5, 1.5, 0, 1.5, 9.5. Sorted with their
        // weights: 0 (2), 1.5 (2), 1.5 (1), 3.5 (1), 9.5 (1); the cumulative
        // weight 2, 4 reaches 3.5 at 1.5.
        let scale = residual_scale(&residuals, &weights);
        assert!((scale - 1.4826 * 1.5).abs() < 1e-15);
    }

    #[test]
    fn the_scale_is_zero_when_most_of_the_weight_fits_exactly() {
        let residuals = [0.0, 0.0, 0.0, 4.0];
        assert_eq!(residual_scale(&residuals, &[1.0; 4]), 0.0);
    }
}
