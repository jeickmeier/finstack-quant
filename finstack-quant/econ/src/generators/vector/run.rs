//! Validate dimensions before constructing vector paths.
//! Driver order is fixed by the design. Simulated shocks and time-varying
//! weights belong to the realized path, while frozen regimes have distinct
//! population targets.

use super::{
    VectorDesign as Design, VectorLaw, shocks,
    system::{Mat, System, matrix},
};
use crate::{
    check_finite,
    cointegration::decompose,
    generators::{Budget, Layout, Simulation, invalid},
};
use finstack_quant_core::Result;
use finstack_quant_core::math::summation::scaled_dot;
use nalgebra::DVector;

fn shape(x: &[Vec<f64>], n: usize, m: usize) -> Result<()> {
    if x.len() != n || x.iter().any(|row| row.len() != m) {
        return Err(invalid("inconsistent vector coefficient axes"));
    }
    check_finite(x.iter().flatten())
}

fn dimensions(
    n: usize,
    blocks: usize,
    rows: usize,
    horizon: usize,
    units: usize,
    budget: Budget,
) -> Result<usize> {
    if n == 0 || units == 0 {
        return Err(invalid("positive dimension and panel size required"));
    }
    let d = n.saturating_mul(blocks);
    let dates = rows.saturating_mul(units);
    let horizons = horizon.saturating_add(1);
    let nn = n.saturating_pow(2);
    let records = dates.saturating_mul(n);
    budget.workspace(
        d.saturating_pow(2)
            .saturating_mul(48)
            .saturating_add(records.saturating_mul(40))
            .saturating_add(rows.saturating_mul(nn).saturating_mul(3))
            .saturating_add(horizons.saturating_mul(nn).saturating_mul(8)),
    )?;
    // Allow for both regime solves, including covariance doubling, and
    // reserve the same budget for any subsequent quantile transformations.
    let work = d.saturating_pow(3).saturating_mul(320).saturating_add(
        d.saturating_pow(2)
            .saturating_mul(n)
            .saturating_mul(dates.saturating_add(horizons.saturating_mul(2)))
            .saturating_mul(6),
    );
    budget.work(work, "vector population targets")?;
    Ok(work)
}

fn validate(impact: &[Vec<f64>], intercept: Option<&[f64]>, lags: &[Vec<Vec<f64>>]) -> Result<()> {
    let n = impact.len();
    shape(impact, n, n)?;
    decompose(matrix(impact), true)?;
    if let Some(c) = intercept {
        if c.len() != n {
            return Err(invalid("one intercept per equation required"));
        }
        check_finite(c)?;
    }
    for block in lags {
        shape(block, n, n)?;
    }
    Ok(())
}

fn names(n: usize) -> Vec<String> {
    (1..=n).map(|i| format!("x{i}")).collect()
}

pub(in crate::generators) fn layout(
    design: &Design,
    rows: usize,
    budget: Budget,
) -> Result<Layout> {
    match design {
        Design::ProjectionIv {
            relevance,
            effect,
            horizon,
        } => {
            check_finite(&[*relevance, *effect])?;
            budget.workspace(
                horizon
                    .saturating_add(1)
                    .saturating_mul(3)
                    .saturating_add(rows.saturating_mul(160)),
            )?;
            Ok(Layout {
                innovations: 4,
                names: vec!["s".into(), "y".into(), "x".into(), "z".into()],
            })
        }
        Design::Cointegrated {
            beta,
            correlation,
            scale,
            ..
        } => {
            if beta.is_empty()
                || !(-1.0..=1.).contains(correlation)
                || !(scale.is_finite() && *scale > 0.)
            {
                return Err(invalid("invalid cointegrating regression coefficients"));
            }
            check_finite(beta)?;
            let k = beta.len() + 1;
            budget.workspace(rows.saturating_mul(k).saturating_mul(40))?;
            let mut columns = vec!["y".into()];
            columns.extend(names(beta.len()));
            Ok(Layout {
                innovations: k,
                names: columns,
            })
        }
        Design::Vecm {
            adjustment,
            cointegrating,
            differences,
            impact,
            intercept,
            horizon,
        } => {
            let n = impact.len();
            dimensions(n, differences.len() + 1, rows, *horizon, 1, budget)?;
            let r = adjustment.first().map_or(0, Vec::len);
            if r == 0 || r >= n {
                return Err(invalid(
                    "VECM needs rank strictly between zero and its dimension",
                ));
            }
            shape(adjustment, n, r)?;
            shape(cointegrating, n, r)?;
            validate(impact, intercept.as_deref(), differences)?;
            Ok(Layout {
                innovations: n,
                names: names(n),
            })
        }
        Design::Var { law }
        | Design::Independent { law, .. }
        | Design::Heteroskedastic { law, .. }
        | Design::Svarma { law, .. }
        | Design::PanelVar { law, .. }
        | Design::StateDependent { law, .. } => {
            let n = law.impact.len();
            let q = if let Design::Svarma { ma, .. } = design {
                ma.len()
            } else {
                0
            };
            let units = if let Design::PanelVar { units, .. } = design {
                *units
            } else {
                1
            };
            let work = dimensions(
                n,
                law.ar.len().max(1).saturating_add(q),
                rows,
                law.horizon,
                units,
                budget,
            )?;
            validate(&law.impact, law.intercept.as_deref(), &law.ar)?;
            let width = match design {
                Design::Svarma { ma, margins, .. } => {
                    if ma.is_empty() {
                        return Err(invalid("SVARMA requires moving-average coefficients"));
                    }
                    for block in ma {
                        shape(block, n, n)?;
                    }
                    shocks::width(margins, n, rows, work, budget)?
                }
                Design::Independent { margins, .. } => {
                    shocks::width(margins, n, rows, work, budget)?
                }
                Design::Heteroskedastic { path, .. } => shocks::volatility(path, n, rows)?,
                Design::StateDependent {
                    expansion, speed, ..
                } => {
                    if !speed.is_finite()
                        || *speed <= 0.
                        || expansion.is_empty()
                        || expansion.len() != law.ar.len()
                    {
                        return Err(invalid(
                            "expected positive speed and matched regime lag orders",
                        ));
                    }
                    for block in expansion {
                        shape(block, n, n)?;
                    }
                    n + 1
                }
                Design::PanelVar { spread, .. } => {
                    if !spread.is_finite() || *spread < 0. {
                        return Err(invalid("invalid unit dispersion"));
                    }
                    let labels = (1..=units)
                        .flat_map(|u| (1..=n).map(move |i| format!("unit{u}_x{i}")))
                        .collect();
                    return Ok(Layout {
                        innovations: 2 * n * units,
                        names: labels,
                    });
                }
                _ => n,
            };
            Ok(Layout {
                innovations: width,
                names: names(n),
            })
        }
    }
}

fn panel(law: &VectorLaw, units: usize, spread: f64, z: &[Vec<f64>]) -> Result<Simulation> {
    let mut sim = Simulation::default();
    let sys = System::from_law(law, &[], &mut sim)?;
    sys.population(&mut sim, "within_", true)?;
    let n = law.impact.len();
    let offsets: Vec<_> = z[0][n * units..].iter().map(|&v| spread * v).collect();
    let mut x = Mat::zeros(sys.transition.nrows(), units);
    for row in z {
        let e = Mat::from_column_slice(n, units, &row[..n * units]);
        x = &sys.transition * x + &sys.impact * e;
        let mut values = Vec::with_capacity(n * units);
        for (i, mut unit) in x.column_iter_mut().enumerate() {
            unit += &sys.constant;
            for j in 0..n {
                values.push(unit[j] + offsets[i * n + j]);
            }
        }
        sim.values.push(values);
    }
    sim.truth.insert("unit_effects".into(), offsets);
    Ok(sim)
}

fn regimes(
    law: &VectorLaw,
    expansion: &[Vec<Vec<f64>>],
    speed: f64,
    z: &[Vec<f64>],
) -> Result<Simulation> {
    let mut sim = Simulation::default();
    let low = System::from_law(law, &[], &mut sim)?;
    let mut high = System::from_law(law, &[], &mut sim)?;
    let n = law.impact.len();
    for (i, block) in expansion.iter().enumerate() {
        high.transition
            .view_mut((0, i * n), (n, n))
            .copy_from(&matrix(block));
    }
    low.population(&mut sim, "recession_", true)?;
    high.population(&mut sim, "expansion_", true)?;
    let mut x = DVector::zeros(low.transition.nrows());
    let mut state = 0.;
    for row in z {
        let w = shocks::weight(&mut state, row[n], speed);
        x = (&low.transition * (1. - w) + &high.transition * w) * x
            + &low.impact * DVector::from_column_slice(&row[..n])
            + &low.constant;
        sim.values.push(x.as_slice()[..n].to_vec());
        sim.push("state", state);
        sim.push("weight", w);
    }
    Ok(sim)
}

pub(in crate::generators) fn simulate(design: &Design, z: &[Vec<f64>]) -> Result<Simulation> {
    let mut sim = Simulation::default();
    match design {
        Design::Var { law }
        | Design::Independent { law, .. }
        | Design::Svarma { law, .. }
        | Design::Heteroskedastic { law, .. } => {
            let ma = if let Design::Svarma { ma, .. } = design {
                ma.as_slice()
            } else {
                &[]
            };
            let sys = System::from_law(law, ma, &mut sim)?;
            let n = law.impact.len();
            let mut shocks = Vec::with_capacity(n * z.len());
            match design {
                Design::Independent { margins, .. } | Design::Svarma { margins, .. } => {
                    for row in z {
                        shocks.extend(shocks::independent(margins, row)?);
                    }
                }
                Design::Heteroskedastic { path, .. } => {
                    let variance = shocks::variances(path, z, n, &mut sim)?;
                    for (row, scale) in z.iter().zip(variance.chunks_exact(n)) {
                        shocks.extend(row.iter().zip(scale).map(|(e, v)| e * v.sqrt()));
                    }
                    sim.truth.insert("variances".into(), variance);
                }
                _ => shocks.extend(z.iter().flatten().copied()),
            }
            let prefix = if matches!(design, Design::Heteroskedastic { .. }) {
                "reference_"
            } else {
                ""
            };
            sys.population(&mut sim, prefix, true)?;
            sys.history(&mut sim, shocks)?;
        }
        Design::Vecm {
            adjustment,
            cointegrating,
            differences,
            impact,
            intercept,
            horizon,
        } => {
            let sys = System::correction(
                adjustment,
                cointegrating,
                differences,
                impact,
                intercept.as_deref(),
                *horizon,
            )?;
            sys.population(&mut sim, "", false)?;
            sys.history(&mut sim, z.iter().flatten().copied().collect())?;
            let b = matrix(cointegrating).transpose();
            let mut errors = Vec::with_capacity(z.len() * b.nrows());
            for row in &sim.values {
                let gap = &b * DVector::from_column_slice(row);
                errors.extend_from_slice(gap.as_slice());
            }
            sim.truth.insert("equilibrium_errors".into(), errors);
        }
        Design::PanelVar { law, units, spread } => return panel(law, *units, *spread, z),
        Design::StateDependent {
            law,
            expansion,
            speed,
        } => return regimes(law, expansion, *speed, z),
        Design::Cointegrated {
            beta,
            correlation,
            scale,
            spurious,
        } => {
            let mut x = vec![0.; beta.len()];
            let mut y = 0.;
            for row in z {
                for (value, increment) in x.iter_mut().zip(row) {
                    *value += increment;
                }
                let v = row[beta.len()];
                let u =
                    scale * (correlation * row[0] + (1. - correlation * correlation).sqrt() * v);
                let trend = scaled_dot(&x, beta)?;
                y = if *spurious { y + v } else { trend + u };
                sim.values
                    .push(std::iter::once(y).chain(x.iter().copied()).collect());
                sim.push("equilibrium_errors", y - trend);
            }
            sim.truth.insert("beta".into(), beta.clone());
        }
        Design::ProjectionIv {
            relevance,
            effect,
            horizon,
        } => {
            let (mut y, mut x) = (0., 0.);
            for row in z {
                let s = relevance * row[0] + row[1];
                y = 0.5 * y + effect * s + 0.6 * row[1] + row[2];
                x = 0.3 * x + 0.4 * s + row[3];
                sim.values.push(vec![s, y, x, row[0]]);
                sim.push("confounder", row[1]);
            }
            let mut response = *effect;
            let mut path = Vec::with_capacity(horizon + 1);
            for _ in 0..=*horizon {
                path.push(response);
                response *= 0.5;
            }
            sim.truth.insert("irf".into(), path);
            sim.push("relevance", *relevance);
        }
    }
    Ok(sim)
}
