//! Downward-closed level sets and matched Clenshaw-Curtis / Chebyshev increments.
use super::collocation::{CollocationSpec, invalid};
use finstack_quant_core::{
    Error, Result,
    math::{elementary::cos, integration::GaussHermiteQuadrature},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    f64::consts::{PI, SQRT_2},
};

/// Polynomial approximation space on a rectangular state domain.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProjectionGrid {
    /// Full tensor product of Chebyshev extrema and polynomial degrees.
    Tensor,
    /// Anisotropic nested Smolyak grid, optionally refined by residuals.
    Smolyak,
}

pub(super) const MAX_NODES: usize = 256;
pub(super) const MAX_LEVEL: usize = 5;

pub(super) struct Grid {
    pub levels: Vec<Vec<usize>>,
    pub nodes: Vec<Vec<f64>>,
    pub powers: Vec<Vec<usize>>,
}

fn axis(grid: ProjectionGrid, index: usize) -> Vec<(f64, usize)> {
    let cos_at = |j: usize, d: usize| cos(PI * j as f64 / d as f64);
    match grid {
        ProjectionGrid::Tensor => (0..=index).map(|j| (cos_at(j, index), j)).collect(),
        ProjectionGrid::Smolyak => match index {
            0 => vec![(0., 0)],
            1 => vec![(-1., 1), (1., 2)],
            level => {
                let count = 1usize << level;
                (0..count / 2)
                    .map(|j| (cos_at(2 * j + 1, count), count / 2 + j + 1))
                    .collect()
            }
        },
    }
}

impl Grid {
    pub(super) fn new(spec: &CollocationSpec) -> Result<Self> {
        let mut grid = Self {
            levels: vec![],
            nodes: vec![],
            powers: vec![],
        };
        match spec.grid {
            ProjectionGrid::Tensor => grid.add(spec, &spec.orders)?,
            ProjectionGrid::Smolyak => {
                grid.add(spec, &vec![0; spec.states.len()])?;
                loop {
                    let next = grid.neighbors().into_iter().find(|level| {
                        level
                            .iter()
                            .zip(&spec.orders)
                            .map(|(&l, &o)| l as f64 / o as f64)
                            .sum::<f64>()
                            <= 1. + 1e-12
                    });
                    let Some(level) = next else {
                        break;
                    };
                    grid.add(spec, &level)?;
                }
            }
        }
        Ok(grid)
    }

    pub(super) fn neighbors(&self) -> BTreeSet<Vec<usize>> {
        let mut out = BTreeSet::new();
        for level in &self.levels {
            for (j, &value) in level.iter().enumerate() {
                if value >= MAX_LEVEL {
                    continue;
                }
                let mut candidate = level.clone();
                candidate[j] += 1;
                if !self.levels.contains(&candidate)
                    && candidate
                        .iter()
                        .enumerate()
                        .filter(|(_, l)| **l > 0)
                        .all(|(axis, _)| {
                            let mut predecessor = candidate.clone();
                            predecessor[axis] -= 1;
                            self.levels.contains(&predecessor)
                        })
                {
                    out.insert(candidate);
                }
            }
        }
        out
    }

    pub(super) fn block(spec: &CollocationSpec, level: &[usize]) -> Result<Self> {
        let mut grid = Self {
            levels: vec![],
            nodes: vec![],
            powers: vec![],
        };
        grid.add(spec, level)?;
        Ok(grid)
    }

    pub(super) fn add(&mut self, spec: &CollocationSpec, level: &[usize]) -> Result<()> {
        let axes: Vec<_> = level.iter().map(|&l| axis(spec.grid, l)).collect();
        let count = axes.iter().fold(1usize, |n, x| n.saturating_mul(x.len()));
        if count > MAX_NODES - self.nodes.len() {
            return Err(invalid("Projection exceeds 256 nodes"));
        }
        for j in 0..count {
            let mut row = Vec::new();
            let mut powers = Vec::new();
            let mut remaining = j;
            for (choices, &[lo, hi]) in axes.iter().zip(&spec.bounds) {
                let (scaled, degree) = choices[remaining % choices.len()];
                remaining /= choices.len();
                row.push(lo + 0.5 * (1. + scaled) * (hi - lo));
                powers.push(degree);
            }
            if self.nodes.contains(&row) {
                return Err(Error::Validation(
                    "Singular collocation grid after mapping to physical units".into(),
                ));
            }
            self.nodes.push(row);
            self.powers.push(powers);
        }
        self.levels.push(level.to_vec());
        Ok(())
    }

    pub(super) fn basis(&self, spec: &CollocationSpec, x: &[f64]) -> Result<Vec<f64>> {
        let mut table = Vec::new();
        for (j, (&v, &[lo, hi])) in x.iter().zip(&spec.bounds).enumerate() {
            let z = 2. * (v - lo) / (hi - lo) - 1.;
            let max = self
                .powers
                .iter()
                .map(|row| row[j])
                .max()
                .unwrap_or_default();
            let mut t = vec![1., z];
            for degree in 2..=max {
                t.push(2. * z * t[degree - 1] - t[degree - 2]);
            }
            table.push(t);
        }
        let row: Vec<_> = self
            .powers
            .iter()
            .map(|index| {
                index
                    .iter()
                    .enumerate()
                    .map(|(j, &d)| table[j][d])
                    .product()
            })
            .collect();
        crate::check_finite(&row)?;
        Ok(row)
    }
}

pub(super) struct Quadrature {
    pub nodes: Vec<(Vec<f64>, f64)>,
    pub variance: f64,
}

impl Quadrature {
    pub(super) fn new(spec: &CollocationSpec) -> Result<Self> {
        let rule = GaussHermiteQuadrature::new(spec.quadrature)?;
        let size = spec.quadrature.saturating_pow(spec.shocks.len() as u32);
        if size > 1024 {
            return Err(invalid("Normal quadrature exceeds 1024 joint nodes"));
        }
        let one: Vec<_> = rule
            .get_points()
            .iter()
            .zip(rule.get_weights())
            .map(|(x, w)| (x * SQRT_2, w / PI.sqrt()))
            .collect();
        let variance = one.iter().map(|(x, w)| w * x * x).sum();
        let mut nodes = Vec::with_capacity(size);
        for q in 0..size {
            let mut row = Vec::new();
            let mut weight = 1.;
            let mut remaining = q;
            for _ in &spec.shocks {
                let (z, w) = one[remaining % one.len()];
                row.push(z);
                weight *= w;
                remaining /= one.len();
            }
            nodes.push((row, weight));
        }
        Ok(Self { nodes, variance })
    }
}
