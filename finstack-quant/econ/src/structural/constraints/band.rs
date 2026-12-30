//! Partial-pivoting elimination on a stacked first-order system.
//!
//! A lead and a lag give half-bandwidth 2n−1. Pivoting can add one more
//! upper band. No horizon-squared matrix is allocated.

use super::types::failure;
use finstack_quant_core::{Result, math::summation::neumaier_sum};

pub(super) struct Band {
    half: usize,
    stride: usize,
    data: Vec<f64>,
}

impl Band {
    pub(super) fn new(size: usize, n: usize) -> Self {
        let half = (2 * n - 1).min(size - 1);
        let stride = 3 * half + 1;
        Self {
            half,
            stride,
            data: vec![0.; size * stride],
        }
    }

    fn offset(&self, i: usize, j: usize) -> usize {
        i * self.stride + self.half + j - i
    }

    pub(super) fn add(&mut self, i: usize, j: usize, amount: f64) {
        let k = self.offset(i, j);
        self.data[k] += amount;
    }

    pub(super) fn solve(mut self, mut rhs: Vec<f64>) -> Result<Vec<f64>> {
        crate::check_finite(&self.data)?;
        crate::check_finite(&rhs)?;
        let n = rhs.len();
        // Row equilibration before pivot selection avoids amplifying differences
        // in the physical units used for distinct equations.
        for (row, b) in self.data.chunks_exact_mut(self.stride).zip(&mut rhs) {
            let scale = crate::max_abs(row);
            if scale == 0. {
                return Err(failure("zero stacked transition Jacobian row"));
            }
            for value in row {
                *value /= scale;
            }
            *b /= scale;
        }
        crate::check_finite(&rhs)?;
        for j in 0..n {
            let last = (j + self.half).min(n - 1);
            let right = (j + 2 * self.half).min(n - 1);
            let mut pivot = j;
            for i in j + 1..=last {
                if self.data[self.offset(i, j)].abs() > self.data[self.offset(pivot, j)].abs() {
                    pivot = i;
                }
            }
            let base = self.offset(j, j);
            if pivot != j {
                let index = self.offset(pivot, j);
                for k in 0..=right - j {
                    self.data.swap(base + k, index + k);
                }
                rhs.swap(j, pivot);
            }
            let diagonal = self.data[base];
            if diagonal == 0. || !diagonal.is_finite() {
                return Err(failure("singular stacked transition Jacobian"));
            }
            for i in j + 1..=last {
                let start = self.offset(i, j);
                let weight = self.data[start] / diagonal;
                if weight == 0. {
                    continue;
                }
                for k in 1..=right - j {
                    self.data[start + k] -= weight * self.data[base + k];
                }
                rhs[i] -= weight * rhs[j];
            }
        }
        for i in (0..n).rev() {
            let right = (i + 2 * self.half).min(n - 1);
            let tail =
                neumaier_sum((i + 1..=right).map(|k| self.data[self.offset(i, k)] * rhs[k]))?;
            rhs[i] = (rhs[i] - tail) / self.data[self.offset(i, i)];
        }
        crate::check_finite(&rhs)?;
        Ok(rhs)
    }
}
