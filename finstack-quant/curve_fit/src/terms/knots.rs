//! Where each cohort's spline takes its knots from.
//!
//! Fixed knots are the same for every cohort, and one basis is built on
//! them. Support knots are chosen for each cohort from a list of candidates
//! by where the cohort's training rows lie: a candidate is kept when it lies
//! inside the range of the rows and its cell holds enough of them. The rule
//! is stated on [`Knots::Support`].

use finstack_quant_core::Result;

use super::NaturalCubic;
use crate::spec::Knots;

/// How the cohorts of one fit get their spline basis.
#[derive(Debug)]
pub(crate) enum KnotPolicy<'a> {
    /// One basis on the spec's fixed knots, the same for every cohort.
    Fixed(NaturalCubic),
    /// Knots each cohort keeps from a list of candidates.
    Support {
        /// The candidates: finite, strictly increasing, at least three.
        candidates: &'a [f64],
        /// Fewest rows a candidate's cell must hold.
        min_count: u32,
    },
}

impl<'a> KnotPolicy<'a> {
    /// The policy `knots` states, which come from a validated spec.
    ///
    /// Fails with a validation error when the basis cannot be built on
    /// fixed knots.
    pub(crate) fn new(knots: &'a Knots) -> Result<Self> {
        Ok(match knots {
            Knots::Fixed { values } => Self::Fixed(NaturalCubic::new(values)?),
            Knots::Support {
                candidates,
                min_count,
            } => Self::Support {
                candidates,
                min_count: *min_count,
            },
        })
    }

    /// The knots of a cohort whose training rows hold the values `x` of the
    /// spline's input, and the basis on them.
    ///
    /// Fails with a validation error when the basis cannot be built on the
    /// knots the cohort keeps.
    pub(crate) fn choose(&self, x: impl Iterator<Item = f64>) -> Result<Chosen> {
        match self {
            Self::Fixed(basis) => Ok(Chosen {
                knots: basis.knots().to_vec(),
                basis: Some(basis.clone()),
            }),
            Self::Support {
                candidates,
                min_count,
            } => {
                let knots = supported(candidates, *min_count, x);
                let basis = if knots.len() < 3 {
                    None
                } else {
                    Some(NaturalCubic::new(&knots)?)
                };
                Ok(Chosen { knots, basis })
            }
        }
    }
}

/// The knots a cohort's rows give its spline.
#[derive(Debug)]
pub(crate) struct Chosen {
    /// The knots, ascending: the spec's fixed knots, or the candidates the
    /// rows support.
    pub(crate) knots: Vec<f64>,
    /// The basis on the knots; `None` when the rows support fewer than the
    /// three a natural cubic spline needs.
    pub(crate) basis: Option<NaturalCubic>,
}

/// The candidates a cohort keeps, ascending: those inside the range of `x`,
/// ends included, whose cell holds at least `min_count` of the values.
///
/// The cell of a candidate runs from the midpoint with the candidate below
/// it up to, and not including, the midpoint with the candidate above it;
/// the first cell has no lower end and the last no upper end. The cells are
/// those of the whole list, so a value in the cell of a candidate outside
/// the range counts for that candidate and for no other. One pass: the
/// values of a candidate that is not kept are not handed to its neighbors.
fn supported(candidates: &[f64], min_count: u32, x: impl Iterator<Item = f64>) -> Vec<f64> {
    let midpoints: Vec<f64> = candidates
        .windows(2)
        // A midpoint rounded onto the lower candidate must still leave
        // that candidate's own coordinate in its cell (CURVE-FIT-010).
        .map(|pair| (0.5 * pair[0] + 0.5 * pair[1]).max(pair[0].next_up()))
        .collect();
    let mut counts = vec![0_u64; candidates.len()];
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    for x in x {
        // The number of midpoints at or below `x` is the position of its
        // cell, so a value on a midpoint belongs to the candidate above.
        counts[midpoints.partition_point(|midpoint| *midpoint <= x)] += 1;
        low = low.min(x);
        high = high.max(x);
    }
    candidates
        .iter()
        .zip(&counts)
        .filter(|(candidate, count)| {
            low <= **candidate && **candidate <= high && **count >= u64::from(min_count)
        })
        .map(|(candidate, _)| *candidate)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CANDIDATES: [f64; 6] = [1.0, 2.0, 3.0, 5.0, 7.0, 10.0];

    /// `count` values at each of `at`.
    fn rows(at: &[(f64, usize)]) -> Vec<f64> {
        at.iter()
            .flat_map(|(x, count)| std::iter::repeat_n(*x, *count))
            .collect()
    }

    fn kept(min_count: u32, x: &[f64]) -> Vec<f64> {
        supported(&CANDIDATES, min_count, x.iter().copied())
    }

    #[test]
    fn a_candidate_is_kept_when_its_cell_holds_enough_rows() {
        // Cells: below 1.5, [1.5, 2.5), [2.5, 4), [4, 6), [6, 8.5), from 8.5.
        let x = rows(&[
            (1.0, 3),
            (1.4, 1),
            (2.4, 2),
            (2.6, 3),
            (3.9, 1),
            (4.0, 4),
            (6.5, 3),
            (8.6, 3),
            (10.0, 1),
        ]);
        // Counts by candidate: 4, 2, 4, 4, 3, 4.
        assert_eq!(kept(3, &x), [1.0, 3.0, 5.0, 7.0, 10.0]);
        assert_eq!(kept(4, &x), [1.0, 3.0, 5.0, 10.0]);
        assert_eq!(kept(2, &x), CANDIDATES);
        assert!(kept(5, &x).is_empty());
    }

    #[test]
    fn a_row_on_a_midpoint_counts_for_the_candidate_above() {
        // 4 is the midpoint of 3 and 5, and 2.5 of 2 and 3.
        let x = rows(&[(1.0, 1), (2.5, 2), (4.0, 2), (10.0, 1)]);
        assert_eq!(kept(2, &x), [3.0, 5.0]);
    }

    #[test]
    fn a_candidate_outside_the_rows_is_dropped_whatever_its_cell_holds() {
        // Rows from 1.2 to 9: the cells of 1 and of 10 hold three rows each
        // and neither candidate lies inside the range.
        let x = rows(&[(1.2, 3), (2.0, 3), (3.0, 3), (5.0, 3), (7.0, 3), (9.0, 3)]);
        assert_eq!(kept(3, &x), [2.0, 3.0, 5.0, 7.0]);
        // The rows at 1.2 and at 9 support no knot: they are not handed to
        // the candidates beside the ones dropped.
        assert!(kept(4, &x).is_empty());
    }

    #[test]
    fn a_candidate_at_an_end_of_the_range_is_inside_it() {
        let x = rows(&[(1.0, 2), (3.0, 2), (10.0, 2)]);
        assert_eq!(kept(2, &x), [1.0, 3.0, 10.0]);
    }

    #[test]
    fn rows_are_counted_once_each_whatever_their_order() {
        let mut x = rows(&[(1.0, 2), (2.0, 2), (3.0, 2), (5.0, 2), (7.0, 2), (10.0, 2)]);
        let ascending = kept(2, &x);
        x.reverse();
        assert_eq!(kept(2, &x), ascending);
        assert_eq!(ascending, CANDIDATES);
    }

    #[test]
    fn no_rows_keep_no_candidate() {
        assert!(kept(1, &[]).is_empty());
    }

    #[test]
    fn fewer_than_three_kept_candidates_give_the_knots_and_no_basis() {
        let knots = Knots::Support {
            candidates: CANDIDATES.to_vec(),
            min_count: 2,
        };
        let policy = KnotPolicy::new(&knots).expect("a policy");
        let thin = rows(&[(1.0, 2), (2.0, 2), (3.0, 1)]);
        let chosen = policy.choose(thin.iter().copied()).expect("no error");
        assert_eq!(chosen.knots, [1.0, 2.0]);
        assert!(chosen.basis.is_none());
        let enough = rows(&[(1.0, 2), (2.0, 2), (3.0, 2)]);
        let chosen = policy.choose(enough.iter().copied()).expect("no error");
        assert_eq!(chosen.knots, [1.0, 2.0, 3.0]);
        assert_eq!(chosen.basis.expect("three knots").knots(), [1.0, 2.0, 3.0]);
    }

    #[test]
    fn fixed_knots_are_every_cohorts_knots() {
        let knots = Knots::Fixed {
            values: CANDIDATES.to_vec(),
        };
        let policy = KnotPolicy::new(&knots).expect("a policy");
        let chosen = policy.choose([4.0, 4.5].into_iter()).expect("no error");
        assert_eq!(chosen.knots, CANDIDATES);
        assert_eq!(chosen.basis.expect("a basis").knots(), CANDIDATES);
    }
}
