//! Observation, sampling and sector diagnostics on their native axes.
//!
//! An observation index, a draw coordinate and a sector label do not share
//! a common ordering. Attach the appropriate labels before layout and carry
//! undefined diagnostics as gaps.

use super::{
    adapters::{Coordinates, axis, plain, row},
    layout::{budget, bytes, invalid},
    types::*,
};
use crate::{
    ChoiceFit, DecompositionFit, DrawSummary, DynamicFactorFit, OutputDecomposition, ParticleFit,
    RollingFit,
};
use finstack_quant_core::Result;

pub(super) fn aligned<T>(data: &[Vec<T>], rows: usize, cols: usize) -> Result<()> {
    if cols == 0 || rows == 0 || data.len() != rows || data.iter().any(|r| r.len() != cols) {
        return Err(invalid("matrix must match both nonempty axes"));
    }
    Ok(())
}

pub(super) fn response(
    model: &'static str,
    frequency: &[f64],
    unit: &str,
    components: [&[f64]; 3],
    phase: &[Option<f64>],
    density: Option<(&str, &[f64])>,
) -> Result<Coordinates> {
    let n = frequency.len();
    let text = unit
        .len()
        .saturating_mul(3)
        .saturating_add(density.map_or(0, |(u, _)| u.len()));
    budget(5, n.saturating_mul(5), text)?;
    if phase.len() != n || frequency.iter().any(|f| !(0.0..=0.5).contains(f)) {
        return Err(invalid(
            "response requires aligned phase and frequencies from zero through 0.5",
        ));
    }
    let mut rows = Vec::with_capacity(5);
    for (name, values) in ["real", "imaginary", "gain"].into_iter().zip(components) {
        rows.push(plain(name, unit, frequency.to_vec(), values)?);
    }
    if phase.iter().any(Option::is_some) {
        rows.push(row("phase", "radians", frequency.to_vec(), phase.to_vec()));
    }
    if let Some((density_unit, values)) = density {
        rows.push(plain("density", density_unit, frequency.to_vec(), values)?);
    }
    Ok((model, "frequency", rows))
}

pub(super) fn choice(f: &ChoiceFit) -> Result<Coordinates> {
    let n = f.classification.len();
    let k = f.categories.len();
    budget(k, n.saturating_mul(k), bytes(&f.categories))?;
    aligned(&f.probabilities, n, k)?;
    if k < 2
        || f.probabilities
            .iter()
            .flatten()
            .any(|v| !(0.0..=1.0).contains(v))
    {
        return Err(invalid(
            "choice requires probabilities for at least two categories",
        ));
    }
    let rows = f
        .categories
        .iter()
        .enumerate()
        .map(|(j, name)| {
            row(
                name,
                "probability",
                axis(0., n),
                f.probabilities.iter().map(|v| Some(v[j])).collect(),
            )
        })
        .collect();
    Ok(("choice", "probabilities", rows))
}

pub(super) fn rolling(f: &RollingFit, units: &[String]) -> Result<Coordinates> {
    let n = f.end_periods.len();
    let k = f.names.len();
    budget(
        k,
        n.saturating_mul(k),
        bytes(&f.names).saturating_add(bytes(units)),
    )?;
    aligned(&f.coefficients, n, k)?;
    aligned(&f.lower, n, k)?;
    aligned(&f.upper, n, k)?;
    if units.len() != k {
        return Err(invalid("supply one unit per rolling coefficient"));
    }
    let mut rows = Vec::with_capacity(k);
    for (j, (name, unit)) in f.names.iter().zip(units).enumerate() {
        let mut s = row(
            name,
            unit,
            f.end_periods.iter().map(|&x| f64::from(x)).collect(),
            f.coefficients.iter().map(|r| Some(r[j])).collect(),
        );
        s.band = Some(ExhibitBand {
            kind: ExhibitInterval::Confidence,
            level: Some(f.level),
            lower: f.lower.iter().map(|r| r[j]).collect(),
            upper: f.upper.iter().map(|r| r[j]).collect(),
        });
        rows.push(s);
    }
    Ok(("rolling", "coefficients", rows))
}

pub(super) fn dynamic_factor(f: &DynamicFactorFit) -> Result<Coordinates> {
    let n = f.filtered.len();
    let k = f.persistence.len();
    let count = k.saturating_mul(2);
    budget(count, n.saturating_mul(count), count.saturating_mul(48))?;
    let mut rows = Vec::with_capacity(count);
    for (group, values) in [("filtered", &f.filtered), ("smoothed", &f.smoothed)] {
        aligned(values, n, k)?;
        for j in 0..k {
            let mut s = row(
                &format!("factor {}", j + 1),
                "score",
                axis(f64::from(f.first_month), n),
                values.iter().map(|r| Some(r[j])).collect(),
            );
            s.group = Some(group.into());
            rows.push(s);
        }
    }
    Ok(("dynamic_factor", "factors", rows))
}

pub(super) fn draws(f: &DrawSummary, names: &[String]) -> Result<Coordinates> {
    let n = names.len();
    budget(2, n.saturating_mul(2), bytes(names).saturating_mul(2))?;
    if f.mean.len() != n || f.ess.len() != n || f.r_hat.len() != n {
        return Err(invalid("draw diagnostics must match coordinate labels"));
    }
    let mut rows = Vec::new();
    for (name, unit, values) in [("ess", "draws", &f.ess), ("r_hat", "ratio", &f.r_hat)] {
        if values.iter().any(Option::is_some) {
            let mut s = row(name, unit, axis(0., n), values.clone());
            s.x_labels = Some(names.to_vec());
            rows.push(s);
        }
    }
    if rows.is_empty() {
        return Err(invalid(
            "no effective sample sizes or scale reductions available",
        ));
    }
    Ok(("draw_diagnostics", "diagnostics", rows))
}

pub(super) fn particle(f: &ParticleFit, unit: &str) -> Result<Coordinates> {
    let n = f.stages.len();
    budget(4, n.saturating_mul(4), unit.len().saturating_mul(2))?;
    let series = |name: &str, unit: &str, group: &str, value: fn(&crate::ParticleStage) -> f64| {
        let mut s = row(
            name,
            unit,
            axis(1., n),
            f.stages.iter().map(|v| Some(value(v))).collect(),
        );
        s.group = Some(group.into());
        s
    };
    Ok((
        "particle",
        "diagnostics",
        vec![
            series("level", unit, "predicted", |v| v.predicted),
            series("level", unit, "filtered", |v| v.filtered),
            series("ess", "particles", "state", |v| v.state_ess),
            series("ess", "particles", "parameter", |v| v.parameter_ess),
        ],
    ))
}

pub(super) fn decomposition(f: &DecompositionFit, unit: &str) -> Result<Coordinates> {
    let n = f.sectors.len();
    let (view, scale) = match f.method {
        OutputDecomposition::Additive => ("additive", unit),
        OutputDecomposition::Multiplicative => ("multiplicative", "ratio"),
    };
    let mut effects = vec![
        ("change", &f.change),
        ("technology", &f.technology),
        ("final_demand", &f.final_demand),
        ("residual", &f.residual),
    ];
    for (name, values) in [
        ("level", &f.level),
        ("mix", &f.mix),
        ("destination", &f.destination),
    ] {
        if let Some(v) = values {
            if f.method != OutputDecomposition::Additive {
                return Err(invalid(
                    "split demand effects require an additive decomposition",
                ));
            }
            effects.push((name, v));
        }
    }
    let count = effects.len();
    budget(
        count,
        n.saturating_mul(count),
        bytes(&f.sectors)
            .saturating_add(scale.len())
            .saturating_mul(count),
    )?;
    let mut rows = Vec::with_capacity(count);
    for (group, values) in effects {
        let mut s = plain("output", scale, axis(0., n), values)?;
        s.group = Some(group.into());
        s.x_labels = Some(f.sectors.clone());
        rows.push(s);
    }
    Ok(("decomposition", view, rows))
}
