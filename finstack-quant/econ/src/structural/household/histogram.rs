//! Invariant distributions of the sparse policy-induced chains.
//!
//! An initial population selects the mixture when multiple closed classes are
//! reachable. Stationarity is checked against an undamped application of the policy
//! transition.

use super::economy::{failed, invalid};
use crate::{check_work, check_workspace};
use finstack_quant_core::{Result, math::summation::neumaier_sum};

type Edge = (usize, usize, f64);

fn mark(root: usize, edges: &[Vec<usize>], marked: &mut [bool]) {
    let mut stack = vec![root];
    marked[root] = true;
    while let Some(i) = stack.pop() {
        for &j in &edges[i] {
            if !marked[j] {
                marked[j] = true;
                stack.push(j);
            }
        }
    }
}

// In the reversed graph the closed classes are the source components.
// The last tree touching a source must start there. Traversing tree roots
// backwards therefore chooses one anchor per class and skips transients.
fn anchors(n: usize, edges: &[Edge]) -> Vec<usize> {
    let mut reverse = vec![vec![]; n];
    for &(i, j, _) in edges {
        reverse[j].push(i);
    }
    let mut marked = vec![false; n];
    let mut roots = vec![];
    for i in 0..n {
        if !marked[i] {
            mark(i, &reverse, &mut marked);
            roots.push(i);
        }
    }
    marked.fill(false);
    roots.reverse();
    roots.retain(|&i| {
        if marked[i] {
            return false;
        }
        mark(i, &reverse, &mut marked);
        true
    });
    roots
}

// A one-step residual can be tiny even for a point mass in a nearly
// absorbing state. Bound the mean time to the anchors by 2 * 2048 using
// a uniform probability of hitting one within a block of that length.
fn bounded_hitting_time(
    n: usize,
    edges: &[Edge],
    roots: &[usize],
    charge: &mut impl FnMut() -> Result<()>,
) -> Result<bool> {
    let mut hit = vec![0.; n];
    for &i in roots {
        hit[i] = 1.;
    }
    let mut next = vec![0.; n];
    for _ in 0..2048 {
        charge()?;
        next.fill(0.);
        for &(i, j, p) in edges {
            next[i] += p * hit[j];
        }
        for &i in roots {
            next[i] = 1.;
        }
        if next.iter().all(|&x| x >= 0.5) {
            return Ok(true);
        }
        std::mem::swap(&mut hit, &mut next);
    }
    Ok(false)
}

// Grassmann–Taksar–Heyman state elimination for small slow-mixing chains.
// Keep a recurrent anchor at index zero. Summing exit flows directly avoids
// the cancellation of 1 - P_ii when the self-transition is almost certain.
fn eliminate(n: usize, edges: &[Edge], root: usize) -> Result<Vec<f64>> {
    check_workspace(n * n)?;
    check_work(n * n * n, "household Markov elimination")?;
    let index = |i: usize| {
        if i == root {
            0
        } else if i == 0 {
            root
        } else {
            i
        }
    };
    let mut p = vec![vec![0.; n]; n];
    for &(i, j, w) in edges {
        p[index(i)][index(j)] += w;
    }
    for k in (1..n).rev() {
        let (remaining, tail) = p.split_at_mut(k);
        let row = &mut tail[0];
        let exit = neumaier_sum(row[..k].iter().copied())?;
        if !(exit > 0. && exit.is_finite()) {
            return Err(failed("unresolved slow chain exit"));
        }
        row[k] = exit;
        for x in &mut row[..k] {
            *x /= exit;
        }
        for other in remaining {
            let inflow = other[k];
            for (x, &prob) in other.iter_mut().zip(&row[..k]) {
                *x += inflow * prob;
            }
        }
    }
    let mut mass = vec![0.; n];
    mass[0] = 1.;
    for k in 1..n {
        mass[k] = neumaier_sum(p[..k].iter().zip(&mass).map(|(row, x)| row[k] * x))? / p[k][k];
    }
    let total = neumaier_sum(mass.iter().copied())?;
    if !(total > 0. && total.is_finite()) {
        return Err(failed("unresolved slow chain mass"));
    }
    for x in &mut mass {
        *x /= total;
    }
    mass.swap(0, root);
    Ok(mass)
}

pub(super) fn stationary(
    n: usize,
    edges: &[Edge],
    initial: Option<Vec<f64>>,
    mut charge: impl FnMut() -> Result<()>,
) -> Result<(Vec<f64>, usize, f64)> {
    let roots = anchors(n, edges);
    if initial.is_none() && roots.len() != 1 {
        return Err(invalid(
            "nonunique invariant distribution requires initial mass",
        ));
    }
    let bounded = bounded_hitting_time(n, edges, &roots, &mut charge)?;
    let mut mass = if !bounded {
        if n > 128 || roots.len() != 1 {
            return Err(failed("unresolved slow mixing in stationary histogram"));
        }
        eliminate(n, edges, roots[0])?
    } else {
        initial.unwrap_or_else(|| {
            let mut m = vec![0.; n];
            m[roots[0]] = 1.;
            m
        })
    };
    let mut next = vec![0.; n];
    for i in 1..=50000 {
        charge()?;
        next.fill(0.);
        for &(a, b, p) in edges {
            next[b] += p * mass[a];
        }
        if (neumaier_sum(next.iter().copied())? - 1.).abs() > 1e-9 {
            return Err(failed("histogram lost probability mass"));
        }
        let error = neumaier_sum(next.iter().zip(&mass).map(|(x, y)| (x - y).abs()))?;
        if error <= 1e-13 {
            return Ok((mass, i, error));
        }
        if !bounded {
            return Err(failed("Markov elimination failed stationarity check"));
        }
        // Laziness preserves invariant measures and absorption weights
        // while removing periodicity. Check the original law above.
        for (x, &y) in mass.iter_mut().zip(&next) {
            *x = 0.5 * (*x + y);
        }
    }
    Err(failed("stationary histogram failed to converge"))
}
