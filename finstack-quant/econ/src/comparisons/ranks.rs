//! Rank scores, finite null distributions and tie-adjusted inference.
//!
//! Drop zero signed differences before counting ties and selecting the
//! null distribution. Exact tails include the observed mass. Report the
//! original rank statistic even when the probability uses a centered,
//! continuity-corrected normal approximation.

use super::estimation::{
    ComparisonFit, ComparisonLaw, ComparisonMethod, ComparisonSpec, differences, invalid, positive,
    tail,
};
use crate::Alternative;
use finstack_quant_core::{
    Result,
    math::{
        elementary::powi,
        special_functions::{norm_cdf, standard_normal_inv_cdf},
        stats::{RankedOrder, mean, midrank, open_percentile, variance},
        summation::neumaier_sum,
    },
};

fn tie_sizes(order: &RankedOrder) -> Vec<usize> {
    order
        .tie_groups()
        .map(|t| t.end - t.start)
        .filter(|&size| size > 1)
        .collect()
}

// Assign 1 at the low end, then pairs at alternating high and low ends.
fn siegel_rank(i: usize, n: usize) -> usize {
    let j = n - 1 - i;
    (2 * i + 1 + i % 2).min(2 * j + 2 - j % 2)
}

fn scores(values: &[f64], fit: &mut ComparisonFit) -> Result<Vec<f64>> {
    let order = RankedOrder::new(values)?;
    fit.ties.push(tie_sizes(&order));
    let n = values.len();
    let mut ranks = vec![0.; n];
    for block in order.tie_groups() {
        let (a, b) = (block.start, block.end);
        let score = match fit.method {
            ComparisonMethod::SiegelTukey => {
                (a..b).map(|i| siegel_rank(i, n) as f64).sum::<f64>() / (b - a) as f64
            }
            ComparisonMethod::VanDerWaerden => standard_normal_inv_cdf(open_percentile(a, b, n))?,
            _ => 1. + midrank(a, b),
        };
        for &(index, _) in &order.entries()[a..b] {
            ranks[index] = score;
        }
    }
    Ok(ranks)
}

pub(super) fn omnibus(groups: &[Vec<f64>], fit: &mut ComparisonFit) -> Result<()> {
    let pooled: Vec<_> = groups.iter().flatten().copied().collect();
    let scores = scores(&pooled, fit)?;
    // With midranks, the sample variance already includes the tie correction.
    let center = mean(&scores)?.ok_or_else(invalid)?;
    let var = positive(variance(&scores)?.ok_or_else(invalid)?)?;
    let mut offset = 0;
    let mut terms = Vec::with_capacity(groups.len());
    for g in groups {
        let end = offset + g.len();
        let avg = mean(&scores[offset..end])?.ok_or_else(invalid)?;
        terms.push(g.len() as f64 * powi(avg - center, 2));
        offset = end;
    }
    fit.chi(neumaier_sum(terms)? / var, groups.len() - 1)
}

fn exact(fit: &mut ComparisonFit, mass: &[f64], observed: usize) {
    let total = mass.iter().sum::<f64>();
    let lower = mass[..=observed].iter().sum::<f64>() / total;
    let upper = mass[observed..].iter().sum::<f64>() / total;
    fit.p_value = tail(fit.alternative, lower, upper);
    fit.law = ComparisonLaw::Exact;
}

// Count subsets of positive ranks for all possible sign assignments.
fn signed_mass(n: usize) -> Vec<f64> {
    let max = n * (n + 1) / 2;
    let mut mass = vec![0.; max + 1];
    mass[0] = 1.;
    for rank in 1..=n {
        for j in (rank..=rank * (rank + 1) / 2).rev() {
            mass[j] += mass[j - rank];
        }
    }
    mass
}

// Count assignments of m out of n pooled ranks by rank sum. Removing the
// minimum rank sum leaves the distribution indexed directly by U.
fn u_mass(m: usize, n: usize) -> Vec<f64> {
    let m = m.min(n - m);
    let min = m * (m + 1) / 2;
    let max = min + m * (n - m);
    let mut counts = vec![vec![0.; max + 1]; m + 1];
    counts[0][0] = 1.;
    for rank in 1..=n {
        for size in (1..=m.min(rank)).rev() {
            for j in rank..=max {
                counts[size][j] += counts[size - 1][j - rank];
            }
        }
    }
    counts[m].split_off(min)
}

fn normal(fit: &mut ComparisonFit, difference: f64, var: f64, continuity: bool) -> Result<()> {
    let correction = if continuity {
        match fit.alternative {
            Alternative::Less => -0.5,
            Alternative::Greater => 0.5,
            Alternative::TwoSided => difference.clamp(-0.5, 0.5),
        }
    } else {
        0.
    };
    let z = (difference - correction) / positive(var)?.sqrt();
    fit.p_value = tail(fit.alternative, norm_cdf(z)?, norm_cdf(-z)?);
    fit.law = ComparisonLaw::Normal;
    fit.continuity_correction = continuity;
    Ok(())
}

fn signed(spec: &ComparisonSpec, fit: &mut ComparisonFit) -> Result<()> {
    let mut data = if spec.groups.len() == 1 {
        spec.groups[0].clone()
    } else {
        differences(&spec.groups)
    };
    for x in &mut data {
        *x -= spec.null;
    }
    data.retain(|x| *x != 0.);
    let n = data.len();
    if n == 0 {
        return Err(invalid());
    }
    fit.excluded = spec.groups[0].len() - n;
    let ranks = scores(&data.iter().map(|x| x.abs()).collect::<Vec<_>>(), fit)?;
    fit.statistic = neumaier_sum(
        ranks
            .iter()
            .zip(data)
            .filter_map(|(&r, x)| (x > 0.).then_some(r)),
    )?;
    if n <= 50 && fit.ties[0].is_empty() {
        exact(fit, &signed_mass(n), fit.statistic as usize);
        return Ok(());
    }
    let center = n as f64 * (n + 1) as f64 / 4.;
    let var = neumaier_sum(ranks.iter().map(|r| r * r))? / 4.;
    normal(fit, fit.statistic - center, var, true)
}

pub(super) fn rank_sum(spec: &ComparisonSpec, fit: &mut ComparisonFit) -> Result<()> {
    if spec.method == ComparisonMethod::Wilcoxon {
        return signed(spec, fit);
    }
    let pooled: Vec<_> = spec.groups.iter().flatten().copied().collect();
    let ranks = scores(&pooled, fit)?;
    let m = spec.groups[0].len();
    let n = pooled.len();
    fit.statistic = neumaier_sum(ranks[..m].iter().copied())? - m as f64 * (m + 1) as f64 / 2.;
    if n <= 50 && fit.ties[0].is_empty() {
        exact(fit, &u_mass(m, n), fit.statistic as usize);
        return Ok(());
    }
    let pairs = m as f64 * (n - m) as f64;
    let var = variance(&ranks)?.ok_or_else(invalid)? * pairs / n as f64;
    normal(fit, fit.statistic - pairs * 0.5, var, true)
}

// Inserting a new observation in any position adds 0..size-1 concordances.
fn concordance_mass(n: usize) -> Vec<f64> {
    let mut mass = vec![1.];
    for size in 2..=n {
        let mut next = vec![0.; mass.len() + size - 1];
        for (i, p) in mass.into_iter().enumerate() {
            for v in &mut next[i..i + size] {
                *v += p;
            }
        }
        mass = next;
    }
    mass
}

// A Fenwick tree counts preceding Y ranks. Insert a whole X tie run only
// after scoring it, excluding ties on either margin from concordance.
fn kendall_score(x: &RankedOrder, y: &RankedOrder) -> f64 {
    let mut ranks = vec![0; x.len()];
    for block in y.tie_groups() {
        for &(i, _) in &y.entries()[block.start..block.end] {
            ranks[i] = block.start + 1;
        }
    }
    let mut tree = vec![0usize; x.len() + 1];
    let mut score = 0.;
    for block in x.tie_groups() {
        let entries = &x.entries()[block.start..block.end];
        let count = |mut i: usize| {
            let mut s = 0;
            while i > 0 {
                s += tree[i];
                i &= i - 1;
            }
            s
        };
        for &(i, _) in entries {
            score += count(ranks[i] - 1) as f64 - (block.start - count(ranks[i])) as f64;
        }
        for &(i, _) in entries {
            let mut j = ranks[i];
            while j < tree.len() {
                tree[j] += 1;
                j += j.isolate_lowest_one();
            }
        }
    }
    score
}

fn tie_terms(sizes: &[usize]) -> (f64, f64, f64) {
    sizes
        .iter()
        .fold((0., 0., 0.), |(pairs, triples, weighted), &size| {
            let n = size as f64;
            let count = n * (n - 1.);
            (
                pairs + count,
                triples + count * (n - 2.),
                weighted + count * (2. * n + 5.),
            )
        })
}

pub(super) fn association(spec: &ComparisonSpec, fit: &mut ComparisonFit) -> Result<()> {
    let groups = &spec.groups;
    if fit.method == ComparisonMethod::Spearman {
        let x = scores(&groups[0], fit)?;
        let y = scores(&groups[1], fit)?;
        return super::estimation::association(&x, &y, spec.level, fit);
    }
    let x = RankedOrder::new(&groups[0])?;
    let y = RankedOrder::new(&groups[1])?;
    fit.ties = vec![tie_sizes(&x), tie_sizes(&y)];
    let (a, b, c) = tie_terms(&fit.ties[0]);
    let (d, e, f) = tie_terms(&fit.ties[1]);
    let n = x.len() as f64;
    let pairs = n * (n - 1.);
    let score = kendall_score(&x, &y);
    fit.statistic = 2. * score / positive((pairs - a) * (pairs - d))?.sqrt();
    fit.estimate = Some(fit.statistic);
    if x.len() <= 30 && a == 0. && d == 0. {
        let concordant = ((score + 0.5 * pairs) * 0.5) as usize;
        exact(fit, &concordance_mass(x.len()), concordant);
        return Ok(());
    }
    let var = (pairs * (2. * n + 5.) - c - f) / 18.
        + a * d / (2. * pairs)
        + b * e / (9. * pairs * (n - 2.));
    normal(fit, score, var, false)
}
