//! Validate each study before allocating its innovations or observable rows.
use super::{
    GeneratorDesign, GeneratorFit, GeneratorSource, GeneratorSpec, cross, factor, panel, time,
    vector,
};
use crate::{check_finite, check_names, check_work, check_workspace};
use finstack_quant_core::{
    Error, Result,
    math::random::{Pcg64Rng, path_stream},
};
use std::collections::BTreeMap;

pub(super) fn invalid(reason: &str) -> Error {
    Error::Validation(format!("Generator: {reason}"))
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

fn layout(design: &GeneratorDesign, rows: usize, burn: usize) -> Result<Layout> {
    use GeneratorDesign::*;
    match design {
        Time(s) => time::layout(s, rows),
        Vector(s) => vector::layout(s, rows),
        Cross { beta, outcome } if burn == 0 => cross::layout(beta, outcome, rows),
        Panel { .. } | Staggered { .. } | Propensity { .. } if burn == 0 => {
            panel::layout(design, rows)
        }
        Hac { .. } => panel::layout(design, rows),
        Factors(_) | MultivariateGarch { .. } | Structural { .. } | PolicyEffects { .. } => {
            factor::layout(design, rows)
        }
        _ => Err(invalid(
            "cross sections and entity-major panels require zero burn-in",
        )),
    }
}

fn simulate(design: &GeneratorDesign, z: &[Vec<f64>]) -> Result<Simulation> {
    use GeneratorDesign::*;
    match design {
        Time(s) => time::simulate(s, z),
        Vector(s) => vector::simulate(s, z),
        Cross { beta, outcome } => cross::simulate(beta, outcome, z),
        Panel { .. } | Staggered { .. } | Propensity { .. } | Hac { .. } => {
            panel::simulate(design, z)
        }
        _ => factor::simulate(design, z),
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
    if spec.observations == 0 {
        return Err(invalid("positive observation count required"));
    }
    let rows = spec
        .observations
        .checked_add(spec.burn_in)
        .ok_or_else(|| invalid("sample length overflow"))?;
    check_workspace(rows.saturating_mul(16))?;
    let Layout {
        innovations: width,
        names,
    } = layout(&spec.design, rows, spec.burn_in)?;
    check_names(&names, false)?;
    let columns = names.len();
    let work = rows.saturating_mul(width.saturating_add(columns));
    check_work(work, "economic sample")?;
    // Rectangular impact and measurement matrices can hide a much larger
    // latent path than either the shock axis or the reported observations.
    let states = match &spec.design {
        GeneratorDesign::Factors(f) => f.transition.len(),
        GeneratorDesign::Structural { policy, .. } => policy.model.variables.len(),
        _ => 0,
    };
    check_workspace(
        work.saturating_mul(12)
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
    let (innovations, seed, replicate) = match &spec.source {
        GeneratorSource::Fixed { innovations } => {
            if innovations.len() != rows || innovations.iter().any(|r| r.len() != width) {
                return Err(invalid(&format!(
                    "expected {rows} rows of {width} standard-normal innovations"
                )));
            }
            check_finite(innovations.iter().flatten())?;
            (innovations.clone(), None, None)
        }
        GeneratorSource::Seeded { seed, replicate } => {
            let key = seed
                .parse::<u64>()
                .map_err(|_| invalid("seed must be an unsigned decimal 64-bit integer"))?;
            if seed != &key.to_string() {
                return Err(invalid("use canonical decimal digits for the seed"));
            }
            let mut rng = Pcg64Rng::new(key, path_stream(u64::from(*replicate)));
            let mut z = vec![vec![0.; width]; rows];
            for x in z.iter_mut().flatten() {
                *x = rng.normal(0., 1.)?;
            }
            (z, Some(seed.clone()), Some(*replicate))
        }
    };
    let sim = simulate(&spec.design, &innovations)?;
    if sim.values.len() != rows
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
        names,
        values,
        innovations,
        truth: sim.truth,
        burn_in: spec.burn_in,
        seed,
        replicate,
    })
}
