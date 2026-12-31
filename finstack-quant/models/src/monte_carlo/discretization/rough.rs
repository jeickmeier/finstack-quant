//! Common chronological RL path preparation. Path-local work holds the cell
//! index, previous level and all prior Brownian drives, in that order.
use crate::monte_carlo::{rng::volterra::RiemannLiouvilleVolterra, traits::StepInterval};
use finstack_quant_core::{
    Error, Result,
    math::{
        fractional::HurstExponent,
        scaled::{ScaledFloat as S, scaled_float_sum},
        time_grid::TimeGrid,
    },
};
use std::sync::Arc;

#[derive(Debug, Clone)]
pub(super) struct Driver {
    id: u64,
    rl: Arc<RiemannLiouvilleVolterra>,
}

pub(super) fn breaks(grid: &TimeGrid, nodes: impl Iterator<Item = (f64, f64)>) -> Result<()> {
    let mut previous: Option<(f64, f64)> = None;
    for (end, value) in nodes {
        if let Some((t, v)) = previous
            && !v.eq(&value)
            && t < grid.get_t_max()
        {
            grid.get_index(t)?;
        }
        previous = Some((end, value));
    }
    Ok(())
}

pub(super) struct Cell {
    pub index: usize,
    level: f64,
    drive: f64,
}

impl Cell {
    pub fn commit(self, work: &mut [f64]) {
        work[0] = (self.index + 1) as f64;
        work[1] = self.level;
        work[2 + self.index] = self.drive;
    }
}

impl Driver {
    pub fn new(id: u64, h: HurstExponent, grid: &TimeGrid) -> Result<Self> {
        Ok(Self {
            id,
            rl: Arc::new(RiemannLiouvilleVolterra::new(grid, h)?),
        })
    }
    pub fn validate(&self, id: u64, grid: &TimeGrid) -> Result<()> {
        if self.id != id || self.rl.times() != grid.get_times() {
            return Err(Error::Validation(
                "rough plan requires its bound process and grid".into(),
            ));
        }
        Ok(())
    }
    pub fn preparation_bytes(&self) -> usize {
        self.rl.preparation_bytes()
    }

    pub fn size(&self) -> usize {
        self.rl.times().len() + 1
    }

    pub fn cell(&self, id: u64, step: StepInterval, z: &[f64], work: &[f64]) -> Result<Cell> {
        let i = step.index;
        let t = self.rl.times();
        if id != self.id
            || work.len() != self.size()
            || i >= t.len() - 1
            || !work[0].eq(&(i as f64))
            || (i == 0 && work[1] != 0.)
            || !step.t.eq(&t[i])
            || !step.dt.eq(&(t[i + 1] - t[i]))
            || z.len() != 3
            || z.iter().any(|v| !v.is_finite())
        {
            return Err(Error::Validation(format!(
                "incompatible rough plan, history or draws at cell {i}"
            )));
        }
        let level = self.rl.next_level(&work[2..2 + i], work[1], z[0], z[1])?;
        Ok(Cell {
            index: i,
            level,
            drive: z[0],
        })
    }

    pub fn exponent(&self, i: usize, eta: f64, left: f64) -> Result<f64> {
        if i == 0 || eta == 0. {
            return Ok(0.);
        }
        let v = S::new(self.rl.get_variances()[i]);
        let e = S::new(eta);
        scaled_float_sum([
            e.mul_scaled(S::new(left)),
            e.mul_scaled(e).mul_scaled(v).mul_scaled(S::new(-0.5)),
        ])?
        .to_f64()
    }
}

pub(super) fn interval(t: f64, dt: f64, work: &[f64]) -> StepInterval {
    StepInterval {
        index: work.first().copied().unwrap_or_default() as usize,
        t,
        dt,
    }
}
