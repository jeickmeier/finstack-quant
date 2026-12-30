//! Validate each study before allocating its innovations or observable rows.
use super::{
    GeneratorBatchFit, GeneratorBatchSpec, GeneratorDesign, GeneratorFit, GeneratorOutcome,
    GeneratorSource, GeneratorSpec, cross, factor, panel, time, vector,
};
use crate::{
    check_finite, check_names, check_work, check_workspace, structural::perturb::PrunedPolicy,
};
use finstack_quant_core::{
    Error, Result,
    math::random::{Pcg64Rng, path_stream},
    parallel::try_map_ordered,
};
use std::collections::BTreeMap;

pub(super) fn invalid(reason: &str) -> Error {
    Error::Validation(format!("Generator: {reason}"))
}

// Scale every design's existing work and storage guards by the number
// of retained paths. A smaller scheduler chunk cannot evade these guards.
#[derive(Clone, Copy)]
pub(super) struct Budget(usize);

impl Budget {
    pub(super) fn workspace(self, slots: usize) -> Result<()> {
        check_workspace(slots.saturating_mul(self.0))
    }

    pub(super) fn work(self, steps: usize, label: &str) -> Result<()> {
        check_work(steps.saturating_mul(self.0), label)
    }
}

pub(super) struct Layout {
    pub innovations: usize,
    pub names: Vec<String>,
}

#[derive(Default)]
pub(super) struct Simulation {
    pub values: Vec<Vec<f64>>,
    pub truth: BTreeMap<String, Vec<f64>>,
}

impl Simulation {
    pub(super) fn push(&mut self, key: &str, value: f64) {
        if let Some(values) = self.truth.get_mut(key) {
            values.push(value);
        } else {
            self.truth.insert(key.to_owned(), vec![value]);
        }
    }
}

fn layout(design: &GeneratorDesign, rows: usize, burn: usize, budget: Budget) -> Result<Layout> {
    use GeneratorDesign::*;
    match design {
        Time(s) => time::layout(s, rows, budget),
        Vector(s) => vector::layout(s, rows, budget),
        Cross { beta, outcome } if burn == 0 => cross::layout(beta, outcome, rows, budget),
        Panel { .. } | Staggered { .. } | Propensity { .. } if burn == 0 => {
            panel::layout(design, rows)
        }
        Hac { .. } => panel::layout(design, rows),
        Factors(_) | MultivariateGarch { .. } | Structural { .. } | PolicyEffects { .. } => {
            factor::layout(design, rows, budget)
        }
        _ => Err(invalid(
            "cross sections and entity-major panels require zero burn-in",
        )),
    }
}

fn simulate(
    design: &GeneratorDesign,
    z: &[Vec<f64>],
    law: Option<&PrunedPolicy>,
) -> Result<Simulation> {
    use GeneratorDesign::*;
    match design {
        Time(s) => time::simulate(s, z),
        Vector(s) => vector::simulate(s, z),
        Cross { beta, outcome } => cross::simulate(beta, outcome, z),
        Panel { .. } | Staggered { .. } | Propensity { .. } | Hac { .. } => {
            panel::simulate(design, z)
        }
        _ => factor::simulate(design, z, law),
    }
}

fn available(s: &GeneratorSpec, sim: &Simulation, t: usize, j: usize) -> bool {
    if s.mask.as_ref().is_some_and(|m| !m[t - s.burn_in][j]) {
        return false;
    }
    if j == 0 && sim.truth.get("selected").is_some_and(|v| v[t] == 0.) {
        return false;
    }
    if let GeneratorDesign::Factors(f) = &s.design
        && j >= f.loadings.len() - f.quarterly
    {
        return t >= 4 && (t + 1).is_multiple_of(3);
    }
    true
}

struct Study<'a> {
    spec: &'a GeneratorSpec,
    layout: Layout,
    rows: usize,
    law: Option<PrunedPolicy>,
}

impl<'a> Study<'a> {
    fn new(spec: &'a GeneratorSpec, budget: Budget) -> Result<Self> {
        if spec.observations == 0 {
            return Err(invalid("positive observation count required"));
        }
        let rows = spec
            .observations
            .checked_add(spec.burn_in)
            .ok_or_else(|| invalid("sample length overflow"))?;
        budget.workspace(rows.saturating_mul(16))?;
        let Layout {
            innovations: width,
            names,
        } = layout(&spec.design, rows, spec.burn_in, budget)?;
        check_names(&names, false)?;
        let columns = names.len();
        let work = rows.saturating_mul(width.saturating_add(columns));
        budget.work(work, "economic sample")?;
        // Rectangular impact and measurement matrices can hide a much larger
        // latent path than either the shock axis or the reported observations.
        let states = match &spec.design {
            GeneratorDesign::Factors(f) => f.transition.len(),
            GeneratorDesign::Structural { policy, .. } => policy.model.variables.len(),
            _ => 0,
        };
        budget.workspace(
            work.saturating_mul(12)
                // Per-path map nodes, stream metadata, names and fixed spectrum grids.
                .saturating_add(512)
                .saturating_add(names.iter().map(|n| n.len().div_ceil(8)).sum::<usize>())
                .saturating_add(rows.saturating_mul(32))
                .saturating_add(rows.saturating_mul(states).saturating_mul(2)),
        )?;
        if spec
            .mask
            .as_ref()
            .is_some_and(|m| m.len() != spec.observations || m.iter().any(|r| r.len() != columns))
        {
            return Err(invalid(
                "mask must align with retained rows and named outputs",
            ));
        }

        let law = factor::policy(&spec.design, rows, budget)?;
        Ok(Self {
            spec,
            layout: Layout {
                innovations: width,
                names,
            },
            rows,
            law,
        })
    }

    fn seeded(&self, key: u64, replicate: u32) -> Result<GeneratorFit> {
        let mut rng = Pcg64Rng::new(key, path_stream(u64::from(replicate)));
        let mut z = vec![vec![0.; self.layout.innovations]; self.rows];
        for x in z.iter_mut().flatten() {
            *x = rng.normal(0., 1.)?;
        }
        self.run(z, Some((key, replicate)))
    }

    fn run(
        &self,
        innovations: Vec<Vec<f64>>,
        replicate: Option<(u64, u32)>,
    ) -> Result<GeneratorFit> {
        let spec = self.spec;
        let columns = self.layout.names.len();
        let sim = simulate(&spec.design, &innovations, self.law.as_ref())?;
        if sim.values.len() != self.rows
            || sim.values.iter().any(|r| r.len() != columns)
            || sim
                .truth
                .values()
                .flatten()
                .chain(sim.values.iter().flatten())
                .any(|x| !x.is_finite())
        {
            return Err(Error::Computation(
                "generator produced malformed or nonfinite data".into(),
            ));
        }
        let values = sim
            .values
            .iter()
            .enumerate()
            .skip(spec.burn_in)
            .map(|(t, row)| {
                row.iter()
                    .enumerate()
                    .map(|(j, &x)| available(spec, &sim, t, j).then_some(x))
                    .collect()
            })
            .collect();
        Ok(GeneratorFit {
            names: self.layout.names.clone(),
            values,
            innovations,
            truth: sim.truth,
            burn_in: spec.burn_in,
            seed: replicate.map(|(key, _)| key.to_string()),
            replicate: replicate.map(|(_, index)| index),
        })
    }
}

fn seed_key(seed: &str) -> Result<u64> {
    let key = seed
        .parse::<u64>()
        .map_err(|_| invalid("seed must be an unsigned decimal 64-bit integer"))?;
    if seed != key.to_string() {
        return Err(invalid("use canonical decimal digits for the seed"));
    }
    Ok(key)
}

/// Generate a sample, its exact primitive draws and named model truths.
///
/// # Arguments
///
/// * `spec` - Validated design, positive retained count, optional time burn-in,
///   fixed standard-normal coordinates or a decimal seed and indexed stream,
///   and optional retained-row availability. Random draws are consumed row by row.
///
/// # Errors
///
/// Rejects invalid designs, inconsistent axes, nonfinite paths, unsupported
/// initial conditions and studies exceeding workspace or work limits.
pub fn generate_sample(spec: &GeneratorSpec) -> Result<GeneratorFit> {
    let study = Study::new(spec, Budget(1))?;
    match &spec.source {
        GeneratorSource::Fixed { innovations } => {
            let rows = study.rows;
            let width = study.layout.innovations;
            if innovations.len() != rows || innovations.iter().any(|r| r.len() != width) {
                return Err(invalid(&format!(
                    "expected {rows} rows of {width} standard-normal innovations"
                )));
            }
            check_finite(innovations.iter().flatten())?;
            study.run(innovations.clone(), None)
        }
        GeneratorSource::Seeded { seed, replicate } => study.seeded(seed_key(seed)?, *replicate),
    }
}

/// Simulate independent indexed paths in bounded chunks, preserving failures.
///
/// Each stream is identical to the corresponding standalone seeded sample.
/// Native workers and serial WASM return the same stream order. Numerical
/// path failures occupy their original positions and are never redrawn.
///
/// # Arguments
///
/// * `spec` - Seeded design with a starting stream, positive replication
///   count and scheduling chunk size in 1..=replications. Resource bounds
///   apply to all requested draws together, including burn-in and latent paths.
///
/// # Errors
///
/// Rejects fixed draws, malformed shared settings, wrapping stream ranges,
/// requests above the aggregate limits and invalid design parameters.
pub fn generate_batch(spec: &GeneratorBatchSpec) -> Result<GeneratorBatchFit> {
    let GeneratorSource::Seeded {
        seed,
        replicate: first,
    } = &spec.sample.source
    else {
        return Err(invalid("batches require a seeded sample"));
    };
    let count = spec.replications as usize;
    if spec.chunk_size == 0 || spec.chunk_size > count {
        return Err(invalid(
            "chunk size must lie between one and the replicate count",
        ));
    }
    first
        .checked_add(spec.replications - 1)
        .ok_or_else(|| invalid("replicate index overflow"))?;
    let key = seed_key(seed)?;
    let study = Study::new(&spec.sample, Budget(count))?;
    let mut outcomes = Vec::with_capacity(count);
    for start in (0..count).step_by(spec.chunk_size) {
        let end = start.saturating_add(spec.chunk_size).min(count);
        outcomes.extend(try_map_ordered(start..end, |offset| {
            let replicate = first + offset as u32;
            let (sample, error) = match study.seeded(key, replicate) {
                Ok(sample) => (Some(sample), None),
                Err(Error::Computation(reason)) => (None, Some(reason)),
                Err(e) => return Err(e),
            };
            Ok(GeneratorOutcome {
                replicate,
                sample,
                error,
            })
        })?);
    }
    Ok(GeneratorBatchFit {
        seed: seed.clone(),
        failed: outcomes
            .iter()
            .filter(|entry| entry.error.is_some())
            .count(),
        outcomes,
    })
}
