//! Categorical effects under weighted sum-to-zero coding.
//!
//! With `s_l` the weighted share of level `l` among the term's training
//! rows (one cohort's, or those of every fitted cohort for a term shared in
//! a joint fit), the level effects satisfy `sum_l s_l * alpha_l = 0`. The constraint
//! is a change of variables inside the term, `alpha = Z beta`: every level
//! but one has a free coefficient, and the dependent level's effect is
//! `-sum_l (s_l / s_d) * beta_l`. The solver never sees an equality.

use std::collections::BTreeMap;

use crate::spec::Unseen;

/// A categorical term prepared on its training rows: one cohort's, or
/// those of every fitted cohort for a shared term.
#[derive(Debug, Clone)]
pub(crate) struct CategoricalState {
    /// Levels seen in the training rows, in lexicographic order.
    levels: Vec<String>,
    /// Weighted share of each level; they sum to one.
    shares: Vec<f64>,
    /// Index of the dependent level: the largest share, ties going to the
    /// lexicographically first, so no ratio divides by a thin level's share.
    dependent: usize,
    /// What a level absent from `levels` means.
    unseen: Unseen,
}

impl CategoricalState {
    /// Freeze the levels and shares of the training rows, given each row's
    /// level and fitting weight in the order the rows are accumulated.
    pub(crate) fn prepare<'a>(rows: impl Iterator<Item = (&'a str, f64)>, unseen: Unseen) -> Self {
        let mut totals: BTreeMap<&str, f64> = BTreeMap::new();
        let mut total = 0.0;
        for (level, weight) in rows {
            *totals.entry(level).or_insert(0.0) += weight;
            total += weight;
        }
        let levels: Vec<String> = totals.keys().map(|level| (*level).to_string()).collect();
        let shares: Vec<f64> = totals.values().map(|weight| weight / total).collect();
        let mut dependent = 0;
        for (index, share) in shares.iter().enumerate() {
            if *share > shares[dependent] {
                dependent = index;
            }
        }
        Self {
            levels,
            shares,
            dependent,
            unseen,
        }
    }

    /// Number of free coefficients: one fewer than the number of levels.
    pub(crate) fn width(&self) -> usize {
        self.levels.len().saturating_sub(1)
    }

    /// The levels, in lexicographic order.
    pub(crate) fn levels(&self) -> &[String] {
        &self.levels
    }

    /// The policy for a level the training rows did not hold.
    pub(crate) fn unseen(&self) -> Unseen {
        self.unseen
    }

    /// Index of `level` among the levels seen in training.
    pub(crate) fn level_index(&self, level: &str) -> Option<usize> {
        self.levels
            .binary_search_by(|seen| seen.as_str().cmp(level))
            .ok()
    }

    /// Write the design row of the level at `index` into `row`, which has one
    /// entry per free coefficient.
    pub(crate) fn row(&self, index: usize, row: &mut [f64]) {
        row.fill(0.0);
        if index == self.dependent {
            let base = self.shares[self.dependent];
            for (level, share) in self.shares.iter().enumerate() {
                if level != self.dependent {
                    row[self.free_index(level)] = -share / base;
                }
            }
        } else {
            row[self.free_index(index)] = 1.0;
        }
    }

    /// The ridge penalty on every level's effect, `Z'Z`, row-major over the
    /// free coefficients. Penalizing all effects, not only the free ones,
    /// keeps the fit independent of which level is dependent.
    pub(crate) fn ridge(&self) -> Vec<f64> {
        let width = self.width();
        let base = self.shares[self.dependent];
        let ratios: Vec<f64> = self
            .shares
            .iter()
            .enumerate()
            .filter(|(level, _)| *level != self.dependent)
            .map(|(_, share)| share / base)
            .collect();
        let mut ridge = vec![0.0; width * width];
        for row in 0..width {
            for column in 0..width {
                ridge[row * width + column] = ratios[row] * ratios[column];
            }
            ridge[row * width + row] += 1.0;
        }
        ridge
    }

    /// Every level's effect, in level order, from the free coefficients.
    pub(crate) fn expand(&self, free: &[f64]) -> Vec<f64> {
        let mut row = vec![0.0; self.width()];
        (0..self.levels.len())
            .map(|level| {
                self.row(level, &mut row);
                row.iter()
                    .zip(free)
                    .map(|(weight, value)| weight * value)
                    .sum()
            })
            .collect()
    }

    /// Position of a non-dependent level among the free coefficients.
    fn free_index(&self, level: usize) -> usize {
        if level < self.dependent {
            level
        } else {
            level - 1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROWS: [(&str, f64); 7] = [
        ("USD", 2.0),
        ("EUR", 1.0),
        ("USD", 3.0),
        ("GBP", 0.5),
        ("EUR", 1.5),
        ("JPY", 1.0),
        ("GBP", 1.0),
    ];

    fn state() -> CategoricalState {
        CategoricalState::prepare(ROWS.iter().copied(), Unseen::Error)
    }

    #[test]
    fn levels_are_sorted_and_shares_sum_to_one() {
        let state = state();
        assert_eq!(state.levels(), &["EUR", "GBP", "JPY", "USD"]);
        let expected = [2.5 / 10.0, 1.5 / 10.0, 1.0 / 10.0, 5.0 / 10.0];
        for (share, expected) in state.shares.iter().zip(expected) {
            assert!((share - expected).abs() < 1e-15);
        }
        assert_eq!(state.dependent, 3);
        assert_eq!(state.width(), 3);
        assert_eq!(state.level_index("JPY"), Some(2));
        assert_eq!(state.level_index("CHF"), None);
        assert_eq!(state.unseen(), Unseen::Error);
    }

    #[test]
    fn a_tie_for_the_largest_share_goes_to_the_first_level() {
        let state = CategoricalState::prepare(
            [("B", 1.0), ("A", 1.0), ("C", 0.5)].into_iter(),
            Unseen::Zero,
        );
        assert_eq!(state.levels(), &["A", "B", "C"]);
        assert_eq!(state.dependent, 0);
    }

    #[test]
    fn weighted_effects_sum_to_zero_for_any_free_coefficients() {
        let state = state();
        for free in [[1.0, -2.0, 0.5], [0.0, 0.0, 3.0], [-7.5, 4.25, 1.0]] {
            let effects = state.expand(&free);
            let weighted: f64 = effects
                .iter()
                .zip(&state.shares)
                .map(|(effect, share)| effect * share)
                .sum();
            assert!(weighted.abs() < 1e-14, "{weighted}");
            // A free level's effect is its coefficient.
            assert_eq!(effects[0], free[0]);
            assert_eq!(effects[1], free[1]);
            assert_eq!(effects[2], free[2]);
        }
    }

    #[test]
    fn the_ridge_is_the_sum_of_squared_effects_over_every_level() {
        let state = state();
        let ridge = state.ridge();
        let free = [1.0, -2.0, 0.5];
        let quadratic: f64 = (0..3)
            .flat_map(|row| (0..3).map(move |column| (row, column)))
            .map(|(row, column)| free[row] * ridge[row * 3 + column] * free[column])
            .sum();
        let squares: f64 = state
            .expand(&free)
            .iter()
            .map(|effect| effect * effect)
            .sum();
        assert!((quadratic - squares).abs() < 1e-13);
    }

    #[test]
    fn a_single_level_has_no_free_coefficient_and_an_effect_of_zero() {
        let state =
            CategoricalState::prepare([("ONLY", 2.0), ("ONLY", 1.0)].into_iter(), Unseen::Zero);
        assert_eq!(state.width(), 0);
        assert_eq!(state.expand(&[]), vec![0.0]);
        assert!(state.ridge().is_empty());
        let mut row: [f64; 0] = [];
        state.row(0, &mut row);
    }

    /// Weighted ridge regression of `y` on the level effects alone, solved
    /// through the coding of `state`, returning every level's effect.
    fn fitted_effects(state: &CategoricalState, lambda: f64) -> Vec<f64> {
        let y = [4.0, 1.0, 5.5, -2.0, 0.5, 3.0, -1.0];
        let width = state.width();
        let mut gram = nalgebra::DMatrix::<f64>::zeros(width, width);
        let mut rhs = nalgebra::DVector::<f64>::zeros(width);
        let mut row = vec![0.0; width];
        // Center the response by its weighted mean so the level effects are
        // the whole model.
        let total: f64 = ROWS.iter().map(|(_, weight)| weight).sum();
        let mean: f64 = ROWS
            .iter()
            .zip(y)
            .map(|((_, weight), value)| weight * value)
            .sum::<f64>()
            / total;
        for ((level, weight), value) in ROWS.iter().zip(y) {
            let index = state.level_index(level).expect("seen");
            state.row(index, &mut row);
            for a in 0..width {
                rhs[a] += weight * row[a] * (value - mean);
                for b in 0..width {
                    gram[(a, b)] += weight * row[a] * row[b];
                }
            }
        }
        let ridge = nalgebra::DMatrix::from_row_slice(width, width, &state.ridge());
        let free = (gram + lambda * ridge).lu().solve(&rhs).expect("solvable");
        state.expand(free.as_slice())
    }

    #[test]
    fn fitted_effects_do_not_depend_on_which_level_is_dependent() {
        let reference = state();
        for lambda in [0.0, 0.7, 25.0] {
            let expected = fitted_effects(&reference, lambda);
            for dependent in 0..3 {
                let mut other = reference.clone();
                other.dependent = dependent;
                let effects = fitted_effects(&other, lambda);
                for (effect, expected) in effects.iter().zip(&expected) {
                    assert!(
                        (effect - expected).abs() < 1e-12,
                        "lambda {lambda}, dependent {dependent}"
                    );
                }
            }
        }
    }
}
