//! Repairs can consume only eligible levels of the same entity.
//!
//! A replacement carries both a release day and a last donor period. A
//! later-period donor can already be public at the vintage cutoff but would
//! leak information into an earlier decision made on the recipient row.

use super::{
    prepare::invalid,
    types::{PreparationMissing, PreparationRepair},
};
use crate::{
    FactorBlock, FactorRank, Sample, SampleRow, StaticFactorSpec, check_work,
    ensure_finite_computation, static_factors,
};
use finstack_quant_core::{Error, Result, math::stats::mean};

struct Group<'a> {
    rows: &'a [SampleRow],
    indices: &'a [usize],
    names: &'a [String],
    method: PreparationMissing,
}

impl Group<'_> {
    fn record(
        &self,
        i: usize,
        j: usize,
        x: f64,
        available: i32,
        last_period: i32,
    ) -> Result<PreparationRepair> {
        let row = &self.rows[i];
        Ok(PreparationRepair {
            source_row: self.indices[i],
            column: j,
            method: self.method,
            value: ensure_finite_computation(x, "nonfinite repaired cell")?,
            usable: row.available.max(available),
            last_period,
            uses_future: last_period > row.period,
        })
    }

    fn observed(&self, j: usize) -> Vec<(usize, f64)> {
        self.rows
            .iter()
            .enumerate()
            .filter_map(|(i, r)| r.values[j].map(|x| (i, x)))
            .collect()
    }

    fn interpolate(&self, j: usize, out: &mut Vec<PreparationRepair>) -> Result<()> {
        for pair in self.observed(j).windows(2) {
            let [(a, x), (b, y)] = [pair[0], pair[1]];
            let (left, right) = (&self.rows[a], &self.rows[b]);
            for i in a + 1..b {
                let w = f64::from(self.rows[i].period.abs_diff(left.period))
                    / f64::from(right.period.abs_diff(left.period));
                let level = (1. - w) * x + w * y;
                out.push(self.record(
                    i,
                    j,
                    level,
                    left.available.max(right.available),
                    right.period,
                )?);
            }
        }
        Ok(())
    }

    fn mean(&self, j: usize, out: &mut Vec<PreparationRepair>) -> Result<()> {
        let data = self.observed(j);
        if let Some(&(last, _)) = data.last() {
            let x = mean(&data.iter().map(|&(_, x)| x).collect::<Vec<_>>())?
                .ok_or_else(|| invalid("missing group mean"))?;
            let day = data
                .iter()
                .map(|&(i, _)| self.rows[i].available)
                .max()
                .ok_or_else(|| invalid("missing donor day"))?;
            for (i, row) in self.rows.iter().enumerate() {
                if row.values[j].is_none() {
                    out.push(self.record(i, j, x, day, self.rows[last].period)?);
                }
            }
        }
        Ok(())
    }

    fn factors(&self, rank: usize, out: &mut Vec<PreparationRepair>) -> Result<()> {
        let mut missing = vec![];
        let mut base = Vec::new();
        for (j, _) in self.names.iter().enumerate() {
            let observed = self.observed(j);
            if observed.len() <= rank {
                return Err(invalid("insufficient observations per factor series"));
            }
            let data: Vec<_> = observed.iter().map(|&(_, x)| x).collect();
            base.push(mean(&data)?.ok_or_else(|| invalid("factor series lacks observations"))?);
        }
        let mut x = Vec::with_capacity(self.rows.len());
        for (i, row) in self.rows.iter().enumerate() {
            if row.values.iter().flatten().count() < rank {
                return Err(invalid(
                    "too few observations for the requested factors on a date",
                ));
            }
            x.push(
                row.values
                    .iter()
                    .enumerate()
                    .map(|(j, v)| {
                        v.unwrap_or_else(|| {
                            missing.push((i, j));
                            base[j]
                        })
                    })
                    .collect(),
            );
        }
        let mut model = StaticFactorSpec {
            names: self.names.to_vec(),
            x,
            standardize: false,
            blocks: vec![FactorBlock {
                columns: (0..self.names.len()).collect(),
                cap: rank,
                method: FactorRank::Fixed { rank },
            }],
            forecast: None,
        };
        for _ in 0..500 {
            let fitted = static_factors(&model)?;
            let mut change = 0.0_f64;
            for &(i, j) in &missing {
                let level = fitted.common[i][j];
                let delta = (level - model.x[i][j]).abs() / (1. + level.abs());
                change = change.max(delta);
                model.x[i][j] = level;
            }
            if change <= 1e-11 {
                let day = self
                    .rows
                    .iter()
                    .map(|r| r.available)
                    .max()
                    .ok_or_else(|| invalid("missing donor dates"))?;
                let last = self.rows[self.rows.len() - 1].period;
                for (i, j) in missing {
                    out.push(self.record(i, j, model.x[i][j], day, last)?);
                }
                return Ok(());
            }
        }
        Err(Error::Computation(
            "factor balancing did not converge".into(),
        ))
    }
}

pub(super) fn repair(
    sample: &Sample,
    method: PreparationMissing,
) -> Result<Vec<PreparationRepair>> {
    let mut out = vec![];
    if method == PreparationMissing::Keep {
        return Ok(out);
    }
    let mut offset = 0;
    let mut work = 0usize;
    for rows in sample.rows.chunk_by(|a, b| a.entity == b.entity) {
        let group = Group {
            rows,
            indices: &sample.source_rows[offset..offset + rows.len()],
            names: &sample.names,
            method,
        };
        offset += rows.len();
        if !rows.iter().any(|r| r.values.iter().any(Option::is_none)) {
            continue;
        }
        match method {
            PreparationMissing::Factors { rank } => {
                let n = rows.len();
                let k = group.names.len();
                work = work.saturating_add(
                    n.saturating_mul(k)
                        .saturating_mul(k.min(n))
                        .saturating_mul(500),
                );
                check_work(work, "factor balancing")?;
                group.factors(rank, &mut out)?;
            }
            PreparationMissing::Interpolate => {
                for j in 0..group.names.len() {
                    group.interpolate(j, &mut out)?;
                }
            }
            PreparationMissing::GroupMean => {
                for j in 0..group.names.len() {
                    group.mean(j, &mut out)?;
                }
            }
            PreparationMissing::Keep => {}
        }
    }
    out.sort_unstable_by_key(|r| (r.source_row, r.column));
    Ok(out)
}
