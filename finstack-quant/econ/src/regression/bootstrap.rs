//! Shared pairs bootstrap. Each replication fits all requested coefficients on one draw.
//!
//! Rows are exchangeable only under independent sampling. Cluster resampling keeps
//! observations from a selected group together. Draw status remains in attempt order
//! even when the estimator cannot identify every coefficient.

use crate::{check_level, check_workspace};
use finstack_quant_core::{
    Error, Result,
    math::{
        random::Pcg64Rng,
        stats::{quantile_sorted, std_dev},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub(crate) fn default_replications() -> usize {
    999
}
pub(crate) fn default_level() -> f64 {
    0.95
}

/// Pointwise percentile intervals from resampling observations or independent groups.
///
/// Each draw resamples responses together with their predictors. All requested terms and
/// quantiles share that draw. For clustered sampling the number of sampled groups stays
/// fixed while the number of rows can change.
///
/// # References
///
/// * Cameron and Miller (2015), [A Practitioner’s Guide to Cluster-Robust
///   Inference](https://cameron.econ.ucdavis.edu/research/Cameron_Miller_JHR_2015.pdf). Cluster
///   pairs draws resample whole groups. The failed-draw threshold is an Econ convention.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BootstrapSpec {
    /// Explicit unsigned seed for a reproducible stream of resampling indices.
    pub seed: u32,
    /// Attempted resamples, at least two. Defaults to 999. Failed draws are never replaced.
    #[serde(default = "default_replications")]
    pub replications: usize,
    /// Central interval coverage as a fraction in (0, 1), default 0.95.
    #[serde(default = "default_level")]
    pub level: f64,
    /// Optional group code per input row. Supply at least two distinct groups for
    /// whole-group resampling with replacement. Omit to resample individual rows.
    pub clusters: Option<Vec<i32>>,
}

/// Bootstrap uncertainty for one complete set of regression coefficients.
///
/// Huber vectors follow the single coefficient order in `RobustFit.names`.
/// Quantile vectors list every coefficient for the first probability, then
/// every coefficient for the next, in the order of `QuantileFit.quantiles`.
///
/// Uncertainty is absent if fewer than two draws succeed or more than 5% fail.
/// Intervals are pointwise. They do not provide simultaneous coverage across terms.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BootstrapFit {
    /// Initial seed used for all requested terms.
    pub seed: u32,
    /// Number of attempted draws, including failures.
    pub replications: usize,
    /// Central coverage fraction for each supported coefficient interval.
    pub level: f64,
    /// Distinct resampling groups, absent for independent rows.
    pub cluster_count: Option<usize>,
    /// Number of failed fits omitted from every coefficient's distribution.
    pub failed: usize,
    /// Per-replicate status in draw order, true for a finite fit of every term.
    /// Failed replicates remain here even when inference is suppressed.
    pub successful: Vec<bool>,
    /// Sample standard deviations over successful draws in coefficient units. Absent
    /// when too few draws succeed or the failure rate exceeds 5%.
    pub std_errors: Option<Vec<f64>>,
    /// Interpolated lower percentile for each term, absent with the standard errors.
    pub lower: Option<Vec<f64>>,
    /// Interpolated upper percentile for each term, absent with the standard errors.
    pub upper: Option<Vec<f64>>,
    /// Limitations from small group counts, failed draws or suppressed inference.
    pub warnings: Vec<String>,
}

pub(super) fn groups(ids: &[i32], n: usize) -> Result<Vec<Vec<usize>>> {
    if ids.len() != n {
        return Err(Error::Validation(
            "bootstrap needs one cluster code per row".into(),
        ));
    }
    let mut rows: BTreeMap<i32, Vec<usize>> = BTreeMap::new();
    for (i, &id) in ids.iter().enumerate() {
        rows.entry(id).or_default().push(i);
    }
    if rows.len() < 2 {
        return Err(Error::Validation(
            "bootstrap requires at least two clusters".into(),
        ));
    }
    Ok(rows.into_values().collect())
}

// A serial loop or Rayon job owns both its resampled data and its estimator
// scratch space. No mutable storage is shared between simultaneous fits.
#[derive(Default)]
struct DrawBuffers<W> {
    x: Vec<f64>,
    y: Vec<f64>,
    work: W,
}

pub(crate) fn bootstrap<W: Default>(
    x: &[f64],
    y: &[f64],
    width: usize,
    spec: &BootstrapSpec,
    terms: usize,
    workspace_per_row: usize,
    fit: impl Fn(&[f64], &[f64], &mut W) -> Result<Vec<f64>> + Sync,
) -> Result<BootstrapFit> {
    check_level(spec.level)?;
    if spec.replications < 2
        || y.is_empty()
        || terms == 0
        || y.len().checked_mul(width) != Some(x.len())
    {
        return Err(Error::Validation(
            "bootstrap requires aligned observations, coefficients and at least two draws".into(),
        ));
    }
    // Keep the original fit, all successful slopes and one resampled fit
    // within the same memory budget. Allow for Vec growth in draw buffers.
    let draw_cost = width
        .saturating_add(2)
        .saturating_mul(2)
        .saturating_add(workspace_per_row);
    let storage = terms
        .saturating_mul(spec.replications.saturating_add(8))
        .saturating_add(spec.replications.div_ceil(size_of::<f64>()))
        .saturating_add(y.len().saturating_mul(workspace_per_row.saturating_add(16)));
    check_workspace(storage.saturating_add(y.len().saturating_mul(draw_cost)))?;
    let blocks = spec
        .clusters
        .as_deref()
        .map(|ids| groups(ids, y.len()))
        .transpose()?;
    let cluster_count = blocks.as_ref().map(Vec::len);
    let mut estimates: Vec<Vec<f64>> = (0..terms)
        .map(|_| Vec::with_capacity(spec.replications))
        .collect();
    // Generate draws in strict serial RNG order and process them in bounded
    // batches so retained indices plus simultaneous worker workspaces stay
    // within `check_workspace`. When even one worker batch exceeds the budget,
    // fall back to serial one-draw execution with a single reused index buffer.
    let idx_units = std::mem::size_of::<usize>().div_ceil(std::mem::size_of::<f64>());
    let batch_fits = |workers: usize, max_draw_len: usize, total_indices: usize| -> bool {
        let worker_ws = workers.saturating_mul(max_draw_len.saturating_mul(draw_cost));
        let index_ws = total_indices.saturating_mul(idx_units);
        check_workspace(storage.saturating_add(worker_ws).saturating_add(index_ws)).is_ok()
    };
    #[cfg(not(target_arch = "wasm32"))]
    let workers = rayon::current_num_threads().max(1);
    #[cfg(target_arch = "wasm32")]
    let workers = 1;
    let use_parallel_batches =
        workers > 1 && batch_fits(workers, y.len(), y.len().saturating_mul(workers));
    #[cfg(not(target_arch = "wasm32"))]
    let max_batch = (workers.saturating_mul(4)).min(spec.replications).max(1);

    let run_draw = |indices: &[usize], buffers: &mut DrawBuffers<W>| -> Option<Vec<f64>> {
        let DrawBuffers {
            x: draw_x,
            y: draw_y,
            work,
        } = buffers;
        draw_x.clear();
        draw_y.clear();
        draw_x.reserve(indices.len().saturating_mul(width));
        draw_y.reserve(indices.len());
        for &i in indices {
            draw_x.extend_from_slice(&x[i * width..(i + 1) * width]);
            draw_y.push(y[i]);
        }
        match fit(draw_x, draw_y, work) {
            Ok(values) if values.len() == terms && values.iter().all(|v| v.is_finite()) => {
                Some(values)
            }
            _ => None,
        }
    };

    let mut failed = 0;
    let mut successful = Vec::with_capacity(spec.replications);
    let mut record = |outcome: Option<Vec<f64>>| {
        successful.push(outcome.is_some());
        if let Some(values) = outcome {
            for (sample, value) in estimates.iter_mut().zip(values) {
                sample.push(value);
            }
        } else {
            failed += 1;
        }
    };

    let mut rng = Pcg64Rng::new(u64::from(spec.seed), 0);
    let fill_draw = |rng: &mut Pcg64Rng, indices: &mut Vec<usize>| -> Result<()> {
        indices.clear();
        if let Some(blocks) = &blocks {
            let sampler = Pcg64Rng::index_sampler(blocks.len());
            indices.reserve(y.len());
            for _ in 0..blocks.len() {
                let block = &blocks[sampler.sample(rng)];
                // Unbalanced panels can yield a larger sample than the original.
                let size = indices.len().saturating_add(block.len());
                check_workspace(storage.saturating_add(size.saturating_mul(draw_cost)))?;
                indices.extend_from_slice(block);
            }
        } else {
            let sampler = Pcg64Rng::index_sampler(y.len());
            indices.reserve(y.len());
            indices.extend((0..y.len()).map(|_| sampler.sample(rng)));
        }
        Ok(())
    };

    if use_parallel_batches {
        #[cfg(not(target_arch = "wasm32"))]
        {
            use rayon::prelude::*;
            let mut batch: Vec<Vec<usize>> = Vec::with_capacity(max_batch);
            let mut batch_max_len = 0_usize;
            let mut batch_total_cap = 0_usize;
            let mut serial = DrawBuffers::default();
            let flush = |batch: &mut Vec<Vec<usize>>,
                         batch_max_len: &mut usize,
                         batch_total_cap: &mut usize,
                         extra_live_cap: usize,
                         record: &mut dyn FnMut(Option<Vec<f64>>),
                         serial: &mut DrawBuffers<W>| {
                if batch.is_empty() {
                    return;
                }
                let live_indices = batch_total_cap.saturating_add(extra_live_cap);
                if batch_fits(workers, *batch_max_len, live_indices) {
                    let outcomes: Vec<Option<Vec<f64>>> = batch
                        .par_iter()
                        .map_init(DrawBuffers::default, |buffers, d| run_draw(d, buffers))
                        .collect();
                    for outcome in outcomes {
                        record(outcome);
                    }
                } else {
                    for d in batch.iter() {
                        record(run_draw(d, serial));
                    }
                }
                batch.clear();
                *batch_max_len = 0;
                *batch_total_cap = 0;
            };
            for _ in 0..spec.replications {
                // Flush proactively before allocating the next index buffer so
                // pending draws cannot overlap an over-budget parallel fit.
                if !batch.is_empty()
                    && (batch.len() >= max_batch
                        || !batch_fits(
                            workers,
                            batch_max_len.max(y.len()),
                            batch_total_cap.saturating_add(y.len()),
                        ))
                {
                    flush(
                        &mut batch,
                        &mut batch_max_len,
                        &mut batch_total_cap,
                        0,
                        &mut record,
                        &mut serial,
                    );
                }
                let mut indices = Vec::with_capacity(y.len());
                fill_draw(&mut rng, &mut indices)?;
                let cap = indices.capacity();
                let next_max = batch_max_len.max(indices.len());
                let next_total_cap = batch_total_cap.saturating_add(cap);
                if !batch.is_empty() && !batch_fits(workers, next_max, next_total_cap) {
                    flush(
                        &mut batch,
                        &mut batch_max_len,
                        &mut batch_total_cap,
                        cap,
                        &mut record,
                        &mut serial,
                    );
                }
                if batch_fits(workers, indices.len(), cap) {
                    batch_max_len = batch_max_len.max(indices.len());
                    batch_total_cap = batch_total_cap.saturating_add(cap);
                    batch.push(indices);
                } else {
                    record(run_draw(&indices, &mut serial));
                }
            }
            flush(
                &mut batch,
                &mut batch_max_len,
                &mut batch_total_cap,
                0,
                &mut record,
                &mut serial,
            );
        }
    } else {
        let mut indices = Vec::with_capacity(y.len());
        let mut serial = DrawBuffers::default();
        for _ in 0..spec.replications {
            fill_draw(&mut rng, &mut indices)?;
            record(run_draw(&indices, &mut serial));
        }
    }
    let mut result = BootstrapFit {
        seed: spec.seed,
        replications: spec.replications,
        level: spec.level,
        cluster_count,
        failed,
        successful,
        std_errors: None,
        lower: None,
        upper: None,
        warnings: Vec::new(),
    };
    if let Some(g) = cluster_count
        && g < 30
    {
        result.warnings.push(format!(
            "Only {g} independent clusters. Bootstrap intervals may be unreliable."
        ));
    }
    if failed > 0 {
        result.warnings.push(format!(
            "{failed} of {} draws failed and were excluded.",
            spec.replications
        ));
    }
    if failed > spec.replications / 20 || spec.replications - failed < 2 {
        result
            .warnings
            .push("Insufficient successful draws for bootstrap inference.".into());
        return Ok(result);
    }
    let alpha = (1.0 - spec.level) * 0.5;
    let mut se = Vec::with_capacity(terms);
    let mut lower = Vec::with_capacity(terms);
    let mut upper = Vec::with_capacity(terms);
    let missing = || Error::Internal("bootstrap statistic is unavailable".into());
    for values in &mut estimates {
        values.sort_unstable_by(f64::total_cmp);
        se.push(std_dev(values)?.ok_or_else(missing)?);
        lower.push(quantile_sorted(values, alpha)?.ok_or_else(missing)?);
        upper.push(quantile_sorted(values, 1.0 - alpha)?.ok_or_else(missing)?);
    }
    result.std_errors = Some(se);
    result.lower = Some(lower);
    result.upper = Some(upper);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::math::{stats::LeastSquares, summation::neumaier_sum};

    #[test]
    fn resamples_complete_unbalanced_groups_and_keeps_term_order() {
        let spec = BootstrapSpec {
            seed: 42,
            replications: 200,
            level: 0.95,
            clusters: Some(vec![9, 3, 9]),
        };
        use std::sync::atomic::{AtomicUsize, Ordering};
        let sizes: [AtomicUsize; 5] = std::array::from_fn(|_| AtomicUsize::new(0));
        let run = || {
            bootstrap::<()>(
                &[10., 20., 30.],
                &[1., 2., 3.],
                1,
                &spec,
                2,
                0,
                |x, y, _| {
                    assert_eq!(x.len(), y.len());
                    assert!(
                        x.iter()
                            .zip(y)
                            .all(|(&a, &b)| [(10., 1.), (20., 2.), (30., 3.)].contains(&(a, b)))
                    );
                    assert_eq!(
                        y.iter().filter(|&&z| z == 1.).count(),
                        y.iter().filter(|&&z| z == 3.).count()
                    );
                    sizes[y.len()].fetch_add(1, Ordering::Relaxed);
                    Ok(vec![
                        neumaier_sum(y.iter().copied())?,
                        neumaier_sum(x.iter().copied())?,
                    ])
                },
            )
            .unwrap()
        };
        let a = run();
        assert_eq!(a, run());
        assert!(sizes[2..].iter().all(|v| v.load(Ordering::Relaxed) > 0));
        assert_eq!(a.cluster_count, Some(2));
        assert_eq!(a.lower, Some(vec![4., 40.]));
        assert_eq!(a.upper, Some(vec![8., 80.]));
        assert_eq!(a.failed, 0);
        assert_eq!(a.successful, vec![true; 200]);
    }

    #[test]
    fn exactly_five_percent_failures_still_allow_percentiles() {
        let spec: BootstrapSpec = serde_json::from_str(r#"{"seed":34,"replications":20}"#).unwrap();
        assert_eq!(spec.level, 0.95);
        // NumPy PCG64, seed 34. The first binary design loses rank on
        // draw 19 and the second on draws 1 and 18. Remaining control
        // slopes are independent SVD fits, with type-7 tail percentiles.
        for (x, failures) in [([1., 1., 1., 0., 0.], 1), ([1., 1., 0., 0., 0.], 2)] {
            let calls = std::sync::atomic::AtomicUsize::new(0);
            let fit = bootstrap::<()>(&x, &[2., -1., 4., 3., -2.], 1, &spec, 1, 0, |x, y, _| {
                calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let ols = LeastSquares::fit(x, 1, y, true, None)?;
                Ok(vec![ols.coefficients()[1]])
            })
            .unwrap();
            assert_eq!(fit.failed, failures);
            assert_eq!(fit.successful.len(), 20);
            if failures == 1 {
                assert!(!fit.successful[18]);
            } else {
                assert!(!fit.successful[0]);
                assert!(!fit.successful[17]);
            }
            assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 20);
            if failures == 1 {
                assert!((fit.lower.unwrap()[0] + 3.325).abs() < 1e-12);
                assert!((fit.upper.unwrap()[0] - 4.2625).abs() < 1e-12);
                assert!((fit.std_errors.unwrap()[0] - 2.4748819387571253).abs() < 1e-12);
            } else {
                assert!(fit.std_errors.is_none() && fit.upper.is_none() && fit.lower.is_none());
            }
        }
    }

    #[test]
    fn rejects_bad_draw_requests_before_fitting() {
        let spec: BootstrapSpec = serde_json::from_str(r#"{"seed":0}"#).unwrap();
        assert_eq!(spec.replications, 999);
        for invalid in [
            BootstrapSpec {
                level: 1.,
                ..spec.clone()
            },
            BootstrapSpec {
                replications: 1,
                ..spec.clone()
            },
            BootstrapSpec {
                replications: usize::MAX,
                ..spec.clone()
            },
            BootstrapSpec {
                clusters: Some(vec![1]),
                ..spec.clone()
            },
            BootstrapSpec {
                clusters: Some(vec![1, 1]),
                ..spec
            },
        ] {
            assert!(
                bootstrap::<()>(&[], &[0., 1.], 0, &invalid, 1, 0, |_, _, _| unreachable!())
                    .is_err()
            );
        }
    }
}
