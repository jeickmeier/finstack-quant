//! Categorical effects under weighted sum-to-zero coding.
//!
//! With `s_l` the weighted share of level `l` among the term's training
//! rows (one cohort's, or those of every fitted cohort for a term shared in
//! a joint fit), the level effects satisfy `sum_l s_l * alpha_l = 0`. The constraint
//! is a change of variables inside the term, `alpha = Z beta`: every level
//! but one has a free coefficient, and the dependent level's effect is
//! `-sum_l (s_l / s_d) * beta_l`. The solver never sees an equality.

use std::collections::BTreeMap;

use finstack_quant_core::math::scaled::ScaledFloat;

use crate::solve::dot;
use crate::spec::Unseen;

/// A categorical term prepared on its training rows: one cohort's, or
/// those of every fitted cohort for a shared term.
#[derive(Debug, Clone)]
pub(crate) struct CategoricalState {
    /// Levels seen in the training rows, in lexicographic order.
    levels: Vec<String>,
    /// Weighted share of each level; they sum to one.
    shares: Vec<f64>,
    /// Levels supported by the cohort itself for constraint templates.
    local: Vec<bool>,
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
        // Each cohort's sum fits in f64, but the shared pool can exceed it.
        // Retain the row-order additions and materialize only the ratios.
        let mut totals = BTreeMap::new();
        let mut total = ScaledFloat::new(0.0);
        for (level, weight) in rows {
            let weight = ScaledFloat::new(weight);
            let mass = totals.entry(level).or_insert(ScaledFloat::new(0.0));
            *mass = mass.add_scaled(weight);
            total = total.add_scaled(weight);
        }
        let levels: Vec<String> = totals.keys().map(|level| (*level).to_string()).collect();
        let shares: Vec<f64> = totals
            .values()
            .map(|weight| weight.div_scaled(total).at_exponent(0))
            .collect();
        let mut dependent = 0;
        for (index, share) in shares.iter().enumerate() {
            if *share > shares[dependent] {
                dependent = index;
            }
        }
        Self {
            local: vec![true; levels.len()],
            levels,
            shares,
            dependent,
            unseen,
        }
    }

    /// Narrow comparison eligibility only. The shared coding and prediction
    /// vocabulary still come from every fitted cohort.
    pub(crate) fn for_cohort<'a>(&self, levels: impl Iterator<Item = &'a str>) -> Self {
        let mut state = self.clone();
        state.local.fill(false);
        for level in levels {
            if let Some(index) = self.level_index(level) {
                state.local[index] = true;
            }
        }
        state
    }

    pub(crate) fn local_index(&self, level: &str) -> Option<usize> {
        self.level_index(level).filter(|index| self.local[*index])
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
                dot(&row, free)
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
        let expected = [0.25, 0.15, 0.1, 0.5];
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
    fn pooled_weight_can_exceed_the_range_of_one_cohort_sum() {
        // Three cohorts, each with two equally weighted levels. Their
        // combined weight exceeds binary64, but the shares are exactly halves.
        let state = CategoricalState::prepare(
            [
                ("A", 4e307),
                ("B", 4e307),
                ("A", 4e307),
                ("B", 4e307),
                ("A", 4e307),
                ("B", 4e307),
            ]
            .into_iter(),
            Unseen::Zero,
        );
        assert_eq!(state.shares, [0.5, 0.5]);
        assert_eq!(state.expand(&[10.]), [-10., 10.]);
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
        // Dependent USD effect for the 25/15/10/50 percent mix.
        for (free, dependent) in [
            ([1., -2., 0.5], 0.),
            ([0., 0., 3.], -0.6),
            ([-7.5, 4.25, 1.], 2.275),
        ] {
            let effects = state.expand(&free);
            assert_eq!(&effects[..3], &free);
            assert!((effects[3] - dependent).abs() < 1e-14);
        }
    }

    #[test]
    fn the_ridge_is_the_sum_of_squared_effects_over_every_level() {
        let state = state();
        let ridge = state.ridge();
        // Identity plus the outer product of the three share ratios.
        assert_eq!(ridge.len(), 9);
        for (value, expected) in ridge
            .iter()
            .zip([1.25, 0.15, 0.1, 0.15, 1.09, 0.06, 0.1, 0.06, 1.04])
        {
            assert!((value - expected).abs() < 1e-13);
        }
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

    /// Weighted ridge regression of a fixed response on the level effects
    /// alone, through the coding of `state`, returning every level's effect.
    ///
    /// The design rows, the ridge and the expansion come from `state`, and
    /// the crate's own solver does the fit: nothing is solved here.
    fn fitted_effects(state: &CategoricalState, lambda: f64) -> Vec<f64> {
        use crate::solve::{Block, Fit, System, solve_problem};
        use crate::spec::{Loss, SolveControl};

        const RESPONSE: [f64; 7] = [4.0, 1.0, 5.5, -2.0, 0.5, 3.0, -1.0];
        let width = state.width();
        let weights: Vec<f64> = ROWS.iter().map(|(_, weight)| *weight).collect();
        let mut design = vec![0.0; ROWS.len() * width];
        for ((level, _), row) in ROWS.iter().zip(design.chunks_exact_mut(width)) {
            state.row(state.level_index(level).expect("seen"), row);
        }
        // The penalty with its hyperparameter applied, as the design hands
        // it to the solver.
        let penalty: Vec<f64> = state.ridge().iter().map(|entry| lambda * entry).collect();
        let control = SolveControl {
            tolerance: 1e-10,
            max_iterations: 1,
            min_pivot: 1e-10,
            feasibility_tolerance: 1e-9,
        };
        let blocks = vec![Block {
            design: &design,
            response: &RESPONSE,
            weights: &weights,
            columns: (0..width).collect(),
        }];
        let system = System::new(blocks, &penalty, control.min_pivot)
            .expect("finite")
            .expect("every free coefficient has data behind it");
        let fit = match solve_problem(&system, &Loss::Squared {}, &control, &[]).expect("finite") {
            Fit::Ended(fit) => fit,
            Fit::Refused(refusal) => panic!("no rows to refuse: {refusal:?}"),
        };
        let solution = fit.solution.expect("identified");
        state.expand(&solution.coefficients)
    }

    /// The fitted effects of every level are the same whichever level is
    /// made the dependent one: without a ridge, because every coding spans
    /// the same weighted sum-to-zero effects, and with one, because the
    /// ridge penalizes every level's effect and not only the free ones.
    /// `prepare` always picks the largest share; the other codings are set
    /// here to state the invariance.
    #[test]
    fn fitted_effects_do_not_depend_on_which_level_is_dependent() {
        let reference = state();
        for lambda in [0.0, 0.7, 25.0] {
            let expected = fitted_effects(&reference, lambda);
            assert_eq!(expected.len(), 4);
            for dependent in 0..3 {
                let mut other = reference.clone();
                other.dependent = dependent;
                let effects = fitted_effects(&other, lambda);
                for (effect, expected) in effects.iter().zip(&expected) {
                    assert!(
                        (effect - expected).abs() < 1e-12,
                        "lambda {lambda}, dependent {dependent}: {effect} vs {expected}"
                    );
                }
            }
        }
    }
}
