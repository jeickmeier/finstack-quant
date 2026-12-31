//! Rating scales of 5, 10 and 22 states, and their migration intensities.

use finstack_quant_core::math::summation::neumaier_sum;
use finstack_quant_models::credit::migration::{GeneratorMatrix, RatingScale};

/// Years that a path covers.
pub(crate) const HORIZON: f64 = 5.0;
/// Paths of the cases that keep every path.
pub(crate) const RECORDED_PATHS: usize = 1000;
/// Limit on path starts plus holding-time draws of one simulation.
pub(crate) const WORK_BUDGET: u64 = 1_000_000;

fn rating_scale(n: usize) -> RatingScale {
    match n {
        5 => {
            let labels = ["A", "BBB", "BB", "B", "D"].map(str::to_owned);
            RatingScale::custom(labels.into(), Some("D")).expect("valid scale")
        }
        10 => RatingScale::standard(),
        22 => RatingScale::notched(),
        _ => unreachable!("no rating scale has {n} states"),
    }
}

/// Annual intensities of one-notch moves and of default, which rises from 2 bp for
/// the best rating to 30% for the worst.
pub(crate) fn build_generator(n: usize) -> GeneratorMatrix {
    let default = n - 1;
    let worst = n - 2;
    let mut data = vec![0.0; n * n];
    for from in 0..default {
        let weakness = from as f64 / worst as f64;
        let mut moves = vec![(default, 0.000_2 * 1_500_f64.powf(weakness))];
        if from > 0 {
            moves.push((from - 1, 0.10 - 0.05 * weakness));
        }
        if from < worst {
            moves.push((from + 1, 0.08 + 0.07 * weakness));
        }
        // The diagonal must equal the compensated sum of its row exactly.
        moves.sort_unstable_by_key(|&(to, _)| to);
        let exit = neumaier_sum(moves.iter().map(|&(_, intensity)| intensity)).expect("finite row");
        data[from * n + from] = -exit;
        for (to, intensity) in moves {
            data[from * n + to] = intensity;
        }
    }
    GeneratorMatrix::new(rating_scale(n), &data).expect("valid generator")
}
