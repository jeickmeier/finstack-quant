//! Frozen empirical midranks for both vine estimators.
//!
//! Every observation is located in the sorted training column, including holdout values
//! outside its range. Half steps keep normal and Student quantiles finite without reranking
//! the training sample.

use finstack_quant_core::{Error, Result};

pub(super) fn margins(x: &[f64], k: usize, training: usize) -> Result<Vec<Vec<f64>>> {
    let mut scores = Vec::with_capacity(k);
    for j in 0..k {
        let mut sorted: Vec<_> = x.chunks_exact(k).take(training).map(|row| row[j]).collect();
        sorted.sort_unstable_by(f64::total_cmp);
        if sorted[0] >= sorted[training - 1] {
            return Err(Error::Validation("Constant vine margin".into()));
        }
        let column = x
            .chunks_exact(k)
            .map(|row| {
                let below = sorted.partition_point(|v| *v < row[j]);
                let through = sorted.partition_point(|v| *v <= row[j]);
                (below as f64 + through as f64 + 1.) / (2. * (training + 1) as f64)
            })
            .collect::<Vec<_>>();
        scores.push(column);
    }
    Ok(scores)
}
