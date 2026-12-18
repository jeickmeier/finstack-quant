//! The residual scale the Huber threshold is set from.

/// Consistency factor that makes the median absolute deviation estimate the
/// standard deviation of a normal sample.
const MAD_TO_SIGMA: f64 = 1.4826;

/// Passes [`median_from`] makes from its start before it sorts the values.
const SEARCH_PASSES: usize = 3;

/// The weighted median: the smallest value at which the weight of the rows
/// at or below it reaches half the total weight. The total, and the weight
/// at or below a value, are each summed over their rows in row order.
///
/// `values` and `weights` are row-aligned, the values finite and the weights
/// positive. An empty input gives zero.
///
/// The value is found by selection, not by sorting: [`near_median`] names a
/// value and [`median_from`] searches from it. When the weight on the two
/// sides of a value is equal to rounding, the order of the sums decides
/// whether that value or the next one is the median, and so the order of
/// the rows does.
pub(crate) fn weighted_median(values: &[f64], weights: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let total: f64 = weights.iter().sum();
    let half = 0.5 * total;
    median_from(values, weights, half, near_median(values, weights, half))
}

/// The weight of the rows whose value is at or below `bound`, summed in row
/// order.
fn weight_at_or_below(values: &[f64], weights: &[f64], bound: f64) -> f64 {
    let mut sum = 0.0;
    for (&value, &weight) in values.iter().zip(weights) {
        sum += if value <= bound { weight } else { 0.0 };
    }
    sum
}

/// The weighted median of [`weighted_median`], searched for from `start`:
/// the smallest value whose weight at or below it is at least `half`.
///
/// Each pass sums, in row order, the weight below the value in hand and the
/// weight at or below it, and steps to the next value down or up until the
/// first sum is under `half` and the second is not. From the value the
/// selection names, the first pass usually ends the search. After
/// [`SEARCH_PASSES`] passes the distinct values are sorted and searched by
/// bisection instead, so that a start far from the median costs one sort and
/// not a pass for every value in between. The result is the same from any
/// start. `values` holds at least one row.
fn median_from(values: &[f64], weights: &[f64], half: f64, start: f64) -> f64 {
    let mut candidate = start;
    for _ in 0..SEARCH_PASSES {
        let mut below = 0.0;
        let mut at_or_below = 0.0;
        // The nearest value on either side of the candidate.
        let mut previous = f64::NEG_INFINITY;
        let mut next = f64::INFINITY;
        for (&value, &weight) in values.iter().zip(weights) {
            // A row outside a sum adds zero to it, which leaves the sum as
            // it is, so the loop has no branch to mispredict.
            let under = value < candidate;
            let within = value <= candidate;
            below += if under { weight } else { 0.0 };
            at_or_below += if within { weight } else { 0.0 };
            previous = if under { previous.max(value) } else { previous };
            next = if within { next } else { next.min(value) };
        }
        // The weight at or below `previous` is `below`, and the weight below
        // `next` is `at_or_below`: the same rows in the same order.
        if at_or_below < half && next < f64::INFINITY {
            candidate = next;
        } else if below >= half && previous > f64::NEG_INFINITY {
            candidate = previous;
        } else {
            return candidate;
        }
    }
    let mut distinct = values.to_vec();
    distinct.sort_unstable_by(f64::total_cmp);
    distinct.dedup();
    // The weight at or below a value does not fall as the value rises: each
    // sum adds the same rows in the same order, with more of them counted,
    // and a rounded sum does not fall when a term of it rises.
    let at = distinct.partition_point(|&value| weight_at_or_below(values, weights, value) < half);
    // The weight at or below the largest value is the total, which is not
    // under half of itself, so `at` names a value.
    distinct
        .get(at)
        .or(distinct.last())
        .copied()
        .unwrap_or(candidate)
}

/// A value at or next to the weighted median, by selection on a copy of the
/// rows: the rows are split around their middle value, the half that holds
/// the median is kept, and so on.
///
/// The weight on the low side of a split is summed in the order the
/// selection leaves the rows in, which is not row order. The value is
/// therefore only where [`median_from`] starts its search, and that search
/// does not depend on it. `values` holds at least one row.
fn near_median(values: &[f64], weights: &[f64], half: f64) -> f64 {
    let mut pairs: Vec<(f64, f64)> = values
        .iter()
        .copied()
        .zip(weights.iter().copied())
        .collect();
    let mut rest = pairs.as_mut_slice();
    // Weight of the rows already set aside on the low side.
    let mut below = 0.0;
    loop {
        let middle = rest.len() / 2;
        let (low, pivot, high) = std::mem::take(&mut rest)
            .select_nth_unstable_by(middle, |left, right| left.0.total_cmp(&right.0));
        let low_weight: f64 = low.iter().map(|pair| pair.1).sum();
        if !low.is_empty() && below + low_weight >= half {
            rest = low;
        } else if high.is_empty() || below + low_weight + pivot.1 >= half {
            return pivot.0;
        } else {
            below += low_weight + pivot.1;
            rest = high;
        }
    }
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

    /// The median by sorting: the rows in ascending order of value, ties in
    /// row order, and the first value at which the running weight in that
    /// order reaches half the total. It is the rule in exact arithmetic;
    /// its sums are rounded in another order than the selection's.
    fn by_sorting(values: &[f64], weights: &[f64]) -> f64 {
        let mut order: Vec<usize> = (0..values.len()).collect();
        order.sort_by(|left, right| values[*left].total_cmp(&values[*right]));
        let total: f64 = order.iter().map(|row| weights[*row]).sum();
        let mut running = 0.0;
        for row in order {
            running += weights[row];
            if running >= 0.5 * total {
                return values[row];
            }
        }
        0.0
    }

    /// Whether `median` is the smallest value at which the weight at or
    /// below it, summed in row order, reaches half the total.
    fn is_the_median(values: &[f64], weights: &[f64], median: f64) -> bool {
        let half = 0.5 * weights.iter().sum::<f64>();
        let weight_where = |keep: &dyn Fn(f64) -> bool| -> f64 {
            let mut sum = 0.0;
            for (value, weight) in values.iter().zip(weights) {
                if keep(*value) {
                    sum += weight;
                }
            }
            sum
        };
        values.contains(&median)
            && weight_where(&|value| value <= median) >= half
            && weight_where(&|value| value < median) < half
    }

    /// Numbers in `[0, 1)` from a fixed sequence: additions and products of
    /// integers alone, so the rows are the same on every platform.
    struct Sequence(u64);

    impl Sequence {
        fn next(&mut self) -> f64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 11) as f64 / (1_u64 << 53) as f64
        }
    }

    /// `count` rows: values spread over a range or rounded so that many
    /// tie, with weights of the given kind.
    fn rows(
        sequence: &mut Sequence,
        count: usize,
        tied: bool,
        kind: usize,
    ) -> (Vec<f64>, Vec<f64>) {
        let values = (0..count)
            .map(|_| {
                let value = 20.0 * sequence.next() - 10.0;
                if tied {
                    (4.0 * value).round() / 4.0
                } else {
                    value
                }
            })
            .collect();
        let weights = (0..count)
            .map(|row| match kind {
                0 => 1.0,
                1 => 0.3,
                2 => [0.5, 1.0, 2.0, 4.0][row % 4],
                3 => 0.1 + 2.9 * sequence.next(),
                _ => [0.1, 0.2, 0.3, 0.7][(8.0 * sequence.next()) as usize % 4],
            })
            .collect();
        (values, weights)
    }

    #[test]
    fn unit_weights_give_the_lower_median() {
        assert_eq!(weighted_median(&[5.0, 1.0, 3.0], &[1.0; 3]), 3.0);
        // With an even count the weight at or below a value reaches half at
        // the lower of the two middle values.
        assert_eq!(weighted_median(&[4.0, 1.0, 3.0, 2.0], &[1.0; 4]), 2.0);
    }

    #[test]
    fn the_weighted_median_follows_the_cumulative_weight() {
        let values = [10.0, 20.0, 30.0, 40.0];
        // Weight at or below each value: 1, 2, 7, 8 of a total of 8; half
        // the total is first reached at 30.
        assert_eq!(weighted_median(&values, &[1.0, 1.0, 5.0, 1.0]), 30.0);
        // 4, 5, 6, 8; half the total (4) is reached at 10.
        assert_eq!(weighted_median(&values, &[4.0, 1.0, 1.0, 2.0]), 10.0);
    }

    #[test]
    fn row_order_does_not_change_a_median_whose_sums_are_exact() {
        // Whole weights: every sum is exact, whatever its order.
        let forward = weighted_median(&[1.0, 2.0, 3.0, 4.0, 5.0], &[1.0, 2.0, 1.0, 2.0, 1.0]);
        let shuffled = weighted_median(&[4.0, 1.0, 5.0, 3.0, 2.0], &[2.0, 1.0, 1.0, 1.0, 2.0]);
        assert_eq!(forward, shuffled);
        assert_eq!(forward, 3.0);
    }

    #[test]
    fn row_order_decides_a_tie_of_the_weights() {
        // The absolute residuals of one reweighted solve of twelve rows
        // whose weights are 1, 2 and 3 in turn, rescaled to the effective
        // sample size: 3/7, 6/7 and 9/7, rounded. The six rows at or below
        // 2.778 hold 12 of the 24 parts of the weight, half of it exactly.
        let values = [
            0.7108504152767523,
            0.0,
            3.272530742200999,
            2.941670768578547,
            1.342445967577703,
            4.529531534281546,
            150.4352138111829,
            0.1584299832349103,
            0.8189095170067731,
            4.107883309971896,
            2.7782022164653313,
            5.412231319364864,
        ];
        let weights = [
            0.42857142857142855,
            0.8571428571428571,
            1.2857142857142856,
            0.42857142857142855,
            0.8571428571428571,
            1.2857142857142856,
            0.42857142857142855,
            0.8571428571428571,
            1.2857142857142856,
            0.42857142857142855,
            0.8571428571428571,
            1.2857142857142856,
        ];
        // In row order the weight at or below 2.778 reaches half the total.
        assert_eq!(weighted_median(&values, &weights), 2.7782022164653313);
        // Added in ascending order of value it falls short by rounding.
        assert_eq!(by_sorting(&values, &weights), 2.941670768578547);
        // So it does with the first row moved to the end.
        let mut moved_values = values;
        let mut moved_weights = weights;
        moved_values.rotate_left(1);
        moved_weights.rotate_left(1);
        assert_eq!(
            weighted_median(&moved_values, &moved_weights),
            2.941670768578547
        );
        assert!(is_the_median(&values, &weights, 2.7782022164653313));
        assert!(is_the_median(
            &moved_values,
            &moved_weights,
            2.941670768578547
        ));
    }

    #[test]
    fn the_search_ends_at_the_median_from_any_start() {
        let mut sequence = Sequence(41);
        for count in [1, 2, 3, 9, 64, 257] {
            for tied in [false, true] {
                for kind in 0..5 {
                    let (values, weights) = rows(&mut sequence, count, tied, kind);
                    let half = 0.5 * weights.iter().sum::<f64>();
                    let median = weighted_median(&values, &weights);
                    // Most rows are more passes from the median than the
                    // search makes before it sorts the values.
                    for start in &values {
                        assert_eq!(
                            median_from(&values, &weights, half, *start),
                            median,
                            "{count} rows, tied {tied}, weights of kind {kind}, from {start}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn an_empty_input_has_a_median_of_zero() {
        assert_eq!(weighted_median(&[], &[]), 0.0);
        assert_eq!(residual_scale(&[], &[]), 0.0);
    }

    #[test]
    fn one_row_is_its_own_median_whatever_its_weight() {
        for weight in [1.0, 0.3, 1e-300, f64::MIN_POSITIVE, 5e-324] {
            assert_eq!(weighted_median(&[7.5], &[weight]), 7.5);
        }
    }

    #[test]
    fn every_row_of_one_value_has_that_value_as_its_median() {
        assert_eq!(weighted_median(&[2.5; 9], &[0.3; 9]), 2.5);
        assert_eq!(residual_scale(&[2.5; 9], &[0.3; 9]), 0.0);
    }

    #[test]
    fn the_selection_returns_the_value_the_rule_names() {
        let mut sequence = Sequence(17);
        for count in (1..=64).chain([127, 128, 129, 1_000, 5_001]) {
            for tied in [false, true] {
                for kind in 0..5 {
                    let (values, weights) = rows(&mut sequence, count, tied, kind);
                    let median = weighted_median(&values, &weights);
                    assert!(
                        is_the_median(&values, &weights, median),
                        "{count} rows, tied {tied}, weights of kind {kind}: {median}"
                    );
                }
            }
        }
    }

    #[test]
    fn selection_and_sorting_agree_when_no_sum_depends_on_its_order() {
        let mut sequence = Sequence(29);
        for count in (1..=64).chain([127, 128, 129, 1_000, 5_001]) {
            for tied in [false, true] {
                // Equal weights, of which a sum does not depend on the
                // order; sums of powers of two, which are exact; and uneven
                // weights, of which no sum falls on half the total.
                for kind in 0..4 {
                    let (values, weights) = rows(&mut sequence, count, tied, kind);
                    assert_eq!(
                        weighted_median(&values, &weights),
                        by_sorting(&values, &weights),
                        "{count} rows, tied {tied}, weights of kind {kind}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_order_of_the_sums_decides_a_tie_to_rounding() {
        // The row of value 1 holds half the weight in exact arithmetic.
        let values = [2.0, 3.0, 4.0, 1.0];
        let weights = [0.1, 0.1, 0.1, 0.3];
        // In row order the total is 0.1 + 0.1 + 0.1 + 0.3, which rounds to
        // more than twice 0.3, so the weight at or below 1 falls short of
        // half and the median is the next value.
        assert_eq!(weighted_median(&values, &weights), 2.0);
        assert!(is_the_median(&values, &weights, 2.0));
        // In ascending order the total is 0.3 + 0.1 + 0.1 + 0.1, which
        // rounds to twice 0.3 exactly.
        assert_eq!(by_sorting(&values, &weights), 1.0);
    }

    #[test]
    fn the_scale_equals_a_hand_computed_weighted_mad() {
        let residuals = [-3.0, -1.0, 0.5, 2.0, 10.0];
        let weights = [1.0, 2.0, 2.0, 1.0, 1.0];
        // Weight at or below each sorted residual: 1, 3, 5, 6, 7 of 7; half
        // (3.5) is reached at 0.5, the center.
        // Deviations from 0.5: 3.5, 1.5, 0, 1.5, 9.5. At or below 0 the
        // weight is 2, and at or below 1.5 it is 5, which reaches 3.5.
        let scale = residual_scale(&residuals, &weights);
        assert!((scale - 1.4826 * 1.5).abs() < 1e-15);
    }

    #[test]
    fn the_scale_is_zero_when_most_of_the_weight_fits_exactly() {
        let residuals = [0.0, 0.0, 0.0, 4.0];
        assert_eq!(residual_scale(&residuals, &[1.0; 4]), 0.0);
    }

    #[test]
    fn unit_weight_lower_median_remains_distinct_from_type7_median() {
        let values = [1.0, 2.0, 3.0, 4.0];
        let weights = [1.0; 4];
        assert_eq!(weighted_median(&values, &weights), 2.0);
        assert_eq!(
            finstack_quant_core::math::stats::median(&values).unwrap(),
            Some(2.5)
        );
    }
}
