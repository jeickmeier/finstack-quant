//! Global event regression and untreated-sample imputation.
//!
//! The dynamic regression uses all observations to estimate event effects.
//! Imputation learns the counterfactual on untreated observations before
//! aggregating the exposed residuals by horizon.

use super::estimation::*;
use finstack_quant_core::math::summation::scaled_dot;

fn within(column: &mut [f64], periods: usize) -> Result<()> {
    let units = column.len() / periods;
    for unit in column.chunks_mut(periods) {
        let mean = neumaier_sum(unit.iter().map(|x| x / periods as f64))?;
        for x in unit {
            *x = finite(*x - mean)?;
        }
    }
    for t in 0..periods {
        let mean = neumaier_sum(
            column
                .iter()
                .skip(t)
                .step_by(periods)
                .map(|x| x / units as f64),
        )?;
        for x in column.iter_mut().skip(t).step_by(periods) {
            *x = finite(*x - mean)?;
        }
    }
    Ok(())
}

fn at(p: &Panel, u: usize, t: usize, h: i32) -> bool {
    p.first[u].and_then(|g| g.checked_add_signed(h as isize)) == Some(t)
}

pub(super) fn dynamic(p: &Panel, s: &AdoptionSpec, k: usize) -> Result<Vec<Option<Estimate>>> {
    let periods = p.dates.len();
    let terms = s.horizons.len() + k;
    p.budget(terms, 1)?;
    let mut y: Vec<_> = p.rows.iter().map(|&r| p.y[r]).collect();
    within(&mut y, periods)?;
    let mut x = vec![0.; terms * y.len()];
    let mut counts = vec![];
    for j in 0..terms {
        let mut column = vec![];
        if let Some(&h) = s.horizons.get(j) {
            for u in 0..p.units() {
                for t in 0..periods {
                    column.push(f64::from(at(p, u, t, h)));
                }
            }
            counts.push(column.iter().filter(|&&d| d > 0.).count());
        } else if let Some(c) = &s.covariates {
            column.extend(p.rows.iter().map(|&r| c[r][j - s.horizons.len()]));
        }
        within(&mut column, periods)?;
        for (row, z) in x.chunks_mut(terms).zip(column) {
            row[j] = z;
        }
    }
    let model = fit(&x, &y, terms, false, None)?;
    let mut path = vec![];
    for (j, switches) in counts.into_iter().enumerate() {
        let weights = model.coefficient_weight_column(j)?;
        let mut score = vec![0.; p.units()];
        for (u, (w, e)) in weights
            .chunks(periods)
            .zip(model.residuals().chunks(periods))
            .enumerate()
        {
            score[u] = scaled_dot(w, e)?;
        }
        path.push(Some(Estimate {
            value: model.coefficients()[j],
            score,
            switches,
            clusters: p.units(),
            inference: switches >= 2 && p.units() > 2,
        }));
    }
    Ok(path)
}

fn design(p: &Panel, s: &AdoptionSpec, u: usize, t: usize, stop: usize) -> Vec<f64> {
    let mut row = Vec::new();
    row.extend((1..p.units()).map(|j| f64::from(j == u)));
    row.extend((1..stop).map(|j| f64::from(j == t)));
    if let Some(c) = &s.covariates {
        row.extend_from_slice(&c[p.row(u, t)]);
    }
    row
}

pub(super) fn impute(p: &Panel, s: &AdoptionSpec, k: usize) -> Result<Vec<Option<Estimate>>> {
    let pre = s.horizons.partition_point(|&h| h < 0);
    let periods = p.dates.len();
    // After the last comparison unit adopts, time effects are unidentified.
    let stop = p
        .first
        .iter()
        .map(|g| g.unwrap_or(periods))
        .max()
        .unwrap_or(0);
    if stop <= 1 {
        return Ok(s.horizons.iter().map(|_| None).collect());
    }
    let terms = p.units() + stop - 2 + k;
    p.budget(terms + pre, 3)?;
    check_work(
        p.y.len()
            .saturating_mul(terms)
            .saturating_mul(s.horizons.len()),
        "adoption prediction sensitivities",
    )?;
    let mut x = vec![];
    let mut y = vec![];
    let mut owners = vec![];
    let mut leads = vec![];
    let mut counts = vec![0; pre];
    for u in 0..p.units() {
        for t in 0..p.first[u].unwrap_or(periods) {
            let row = design(p, s, u, t, stop);
            if pre > 0 {
                leads.extend_from_slice(&row);
                for (count, &h) in counts.iter_mut().zip(&s.horizons) {
                    let eligible = at(p, u, t, h);
                    *count += usize::from(eligible);
                    leads.push(f64::from(eligible));
                }
            }
            x.extend(row);
            y.push(p.outcome(u, t));
            owners.push(u);
        }
    }
    // Fit pre-treatment indicators only for the placebo regression. They must
    // not enter the counterfactual model used on exposed observations.
    let mut path = vec![];
    if pre > 0 {
        let placebo = fit(&leads, &y, terms + pre, true, None)?;
        for (j, switches) in counts.into_iter().enumerate() {
            let col = terms + 1 + j;
            let mut score = vec![0.; p.units()];
            for ((&u, &e), w) in owners
                .iter()
                .zip(placebo.residuals())
                .zip(placebo.coefficient_weight_column(col)?)
            {
                score[u] = finite(score[u] + e * w)?;
            }
            path.push(Some(Estimate {
                value: placebo.coefficients()[col],
                score,
                switches,
                clusters: p.units(),
                inference: switches >= 2 && p.units() > 2,
            }));
        }
    }
    if pre == s.horizons.len() {
        return Ok(path);
    }
    let model = fit(&x, &y, terms, true, None)?;
    let jac = model.coefficient_weights()?;
    for &h in &s.horizons[pre..] {
        let mut mean_row = vec![0.; terms + 1];
        let mut diffs = vec![];
        for u in 0..p.units() {
            let Some(t) = p.first[u]
                .and_then(|g| g.checked_add_signed(h as isize))
                .filter(|&t| t < stop)
            else {
                continue;
            };
            let row = design(p, s, u, t, stop);
            let prediction =
                neumaier_sum(std::iter::once(1.).chain(row).enumerate().map(|(j, x)| {
                    mean_row[j] += x;
                    x * model.coefficients()[j]
                }))?;
            diffs.push((u, finite(p.outcome(u, t) - prediction)?));
        }
        if diffs.is_empty() {
            path.push(None);
            continue;
        }
        let switches = diffs.len();
        let value = neumaier_sum(diffs.iter().map(|(_, d)| d / switches as f64))?;
        let mut score = vec![0.; p.units()];
        for (u, d) in diffs {
            score[u] = (d - value) / switches as f64;
        }
        // Propagate the entire untreated fit through the mean prediction,
        // clustering both sources of uncertainty on the same unit index.
        for (i, (&u, &e)) in owners.iter().zip(model.residuals()).enumerate() {
            let w = neumaier_sum(
                mean_row
                    .iter()
                    .enumerate()
                    .map(|(j, m)| m / switches as f64 * jac[j * y.len() + i]),
            )?;
            score[u] = finite(score[u] - e * w)?;
        }
        path.push(Some(Estimate {
            value,
            score,
            switches,
            clusters: p.units(),
            inference: switches >= 2 && p.units() > 2,
        }));
    }
    Ok(path)
}
