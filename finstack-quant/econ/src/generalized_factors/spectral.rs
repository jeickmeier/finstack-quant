//! Pairwise lag products, Hermitian dynamic principal components and inverse filters.
//!
//! Pair counts can differ by lag and series. Preserve the smallest overlap
//! and the spectral mass clipped to restore positive semidefiniteness so
//! callers can assess the effect of missing observations.
use super::{DynamicRankFit, DynamicRankSpec, GeneralizedFactorsSpec, GeneralizedSpectrum};
use crate::{HacKernel, ensure_finite_computation, map_core_numeric, series::spectrum::root};
use finstack_quant_core::{Error, Result, math::summation::neumaier_sum};
use nalgebra::{Complex, DMatrix, linalg::SymmetricEigen};

type C = Complex<f64>;
type Real = DMatrix<f64>;

pub(super) struct Filters {
    pub spectrum: Vec<GeneralizedSpectrum>,
    pub full: Vec<Real>,
    pub cycle: Vec<Real>,
    pub common: Vec<Real>,
    pub total: Vec<Real>,
    pub band: Vec<Real>,
    pub min_overlap: usize,
}

pub(super) fn rows(x: &Real) -> Vec<Vec<f64>> {
    x.row_iter().map(|r| r.iter().copied().collect()).collect()
}

pub(super) fn tolerance(scale: f64, n: usize) -> f64 {
    128. * f64::EPSILON * n as f64 * scale.abs()
}

// The pairwise correction (T-h)/n_ij(h) preserves the usual T divisor
// on complete data. Unequal masks may induce negative spectral mass.
fn lag_products(x: &[Vec<Option<f64>>], b: usize) -> Result<(Vec<Real>, usize)> {
    let n = x.len();
    let p = x[0].len();
    let mut min_overlap = n;
    let mut lags = Vec::with_capacity(b + 1);
    for lag in 0..=b {
        let w =
            HacKernel::Bartlett.weight(lag as f64 / (b + 1) as f64) * (n - lag) as f64 / n as f64;
        let mut a = Real::zeros(p, p);
        for j in 0..p {
            for i in 0..p {
                let mut count = 0;
                let sum = neumaier_sum(x[lag..].iter().zip(x).filter_map(|(y, z)| {
                    let v = y[i]? * z[j]?;
                    count += 1;
                    Some(v)
                }))
                .map_err(|e| map_core_numeric("generalized factor lag products", e))?;
                if count == 0 {
                    return Err(Error::Validation(format!(
                        "no overlap for series {i}, {j} at lag {lag}"
                    )));
                }
                min_overlap = min_overlap.min(count);
                a[(i, j)] = w * (sum / count as f64);
            }
        }
        lags.push(a);
    }
    Ok((lags, min_overlap))
}

fn density(lags: &[Real], bin: usize) -> DMatrix<C> {
    let m = 2 * lags.len() - 1;
    let mut a = lags[0].map(|x| C::new(x, 0.));
    for (h, g) in lags.iter().enumerate().skip(1) {
        let r = root((bin * h) % m, m);
        for j in 0..a.ncols() {
            for i in 0..a.nrows() {
                let x = &mut a[(i, j)];
                x.re += r.re * (g[(i, j)] + g[(j, i)]);
                x.im += r.im * (g[(i, j)] - g[(j, i)]);
            }
        }
    }
    a
}

struct Space {
    spectrum: GeneralizedSpectrum,
    projector: DMatrix<C>,
    signal: DMatrix<C>,
    total: DMatrix<C>,
}

fn decompose(a: DMatrix<C>, rank: usize, frequency: f64) -> Result<Space> {
    if !a.iter().all(|z| z.is_finite()) {
        return Err(Error::Computation("nonfinite factor density".into()));
    }
    let p = a.nrows();
    let eig = SymmetricEigen::try_new(a, f64::EPSILON, 1000)
        .ok_or_else(|| Error::Computation("Hermitian spectral eigensolve failed".into()))?;
    if !eig.eigenvalues.iter().all(|x| x.is_finite())
        || !eig.eigenvectors.iter().all(|z| z.is_finite())
    {
        return Err(Error::Computation("nonfinite spectral eigensystem".into()));
    }
    let mut order: Vec<usize> = (0..p).collect();
    order.sort_by(|&i, &j| eig.eigenvalues[j].total_cmp(&eig.eigenvalues[i]));
    let clipped_mass = ensure_finite_computation(
        eig.eigenvalues.iter().map(|&x| (-x).max(0.)).sum(),
        "spectral correction overflow",
    )?;
    let eigenvalues: Vec<_> = order.iter().map(|&i| eig.eigenvalues[i].max(0.)).collect();
    if eigenvalues[rank - 1] - eigenvalues[rank] <= tolerance(eigenvalues[0], p) {
        return Err(Error::Validation(format!(
            "unidentified dynamic rank at frequency {frequency}"
        )));
    }
    let basis = eig.eigenvectors.select_columns(&order);
    let retained = basis.columns(0, rank);
    let projector = retained * retained.adjoint();
    let mut scaled = basis.clone();
    for (i, &v) in eigenvalues.iter().enumerate() {
        scaled.column_mut(i).scale_mut(v);
    }
    let signal = scaled.columns(0, rank) * retained.adjoint();
    let total = &scaled * basis.adjoint();
    let spectrum = GeneralizedSpectrum {
        frequency,
        eigenvalues,
        clipped_mass,
        projector_real: rows(&projector.map(|x| x.re)),
        projector_imag: rows(&projector.map(|x| x.im)),
    };
    Ok(Space {
        spectrum,
        projector,
        signal,
        total,
    })
}

impl Filters {
    /// Construct window-specific dynamic projectors and covariance sequences.
    ///
    /// # Arguments
    ///
    /// * `spec` - Validated dynamic rank, lag limit, band and projection settings.
    /// * `x` - Centered window rows with missing cells excluded pairwise.
    ///
    /// # Returns
    ///
    /// Filter matrices and spectral diagnostics in the supplied series order.
    ///
    /// # Errors
    ///
    /// Rejects missing lag overlaps, unresolved spectral decompositions and overflow.
    pub fn estimate(spec: &GeneralizedFactorsSpec, x: &[Vec<Option<f64>>]) -> Result<Self> {
        let p = spec.names.len();
        let b = spec.bandwidth;
        let m = 2 * b + 1;
        let history = spec.history.unwrap_or(0);
        let (lags, min_overlap) = lag_products(x, b)?;
        let [lo, hi] = spec.band.unwrap_or([0., 0.5]);
        let zero = Real::zeros(p, p);
        let mut filters = Self {
            min_overlap,
            spectrum: Vec::with_capacity(b + 1),
            full: vec![zero.clone(); m],
            cycle: vec![zero.clone(); m],
            common: vec![zero.clone(); b + 1],
            total: vec![zero.clone(); history + 1],
            band: vec![zero; history + 1],
        };
        for k in 0..=b {
            let f = k as f64 / m as f64;
            let space = decompose(density(&lags, k), spec.rank, f)?;
            let w = if k == 0 { 1. } else { 2. } / m as f64;

            // P(-omega) = conjugate(P(omega)). The two terms of a
            // conjugate pair are folded into a real impulse response.
            for lag in 0..=b {
                let r = root((k * lag) % m, m).conj() * w;
                let forward = space.projector.map(|z| (r * z).re);
                filters.full[b + lag] += &forward;
                if lag > 0 {
                    filters.full[b - lag] += forward.transpose();
                }
                if (lo..=hi).contains(&f) {
                    filters.cycle[b + lag] += &forward;
                    if lag > 0 {
                        filters.cycle[b - lag] += forward.transpose();
                    }
                }
                if lag <= history {
                    filters.total[lag] += space.total.map(|z| (r * z).re);
                    if (lo..=hi).contains(&f) {
                        filters.band[lag] += space.signal.map(|z| (r * z).re);
                    }
                }
                filters.common[lag] += space.signal.map(|z| (r * z).re);
            }
            filters.spectrum.push(space.spectrum);
        }
        if filters
            .common
            .iter()
            .chain(&filters.total)
            .chain(&filters.band)
            .any(|a| a.iter().any(|v| !v.is_finite()))
        {
            return Err(Error::Computation("factor covariance overflow".into()));
        }
        Ok(filters)
    }

    /// Compare adjacent spectral gaps over the requested alternative ranks.
    ///
    /// # Arguments
    ///
    /// * `test` - Validated frequency bin, null rank, upper rank and calibration.
    ///
    /// # Returns
    ///
    /// Ratios in increasing rank order and a rejection when their maximum
    /// strictly exceeds the effective critical value.
    ///
    /// # Errors
    ///
    /// Rejects unresolved denominator gaps and invalid critical-value settings.
    pub fn test(&self, test: &DynamicRankSpec) -> Result<DynamicRankFit> {
        let v = &self.spectrum[test.bin].eigenvalues;
        let mut ratios = Vec::new();
        for i in test.null_rank..test.max_rank {
            let spacing = v[i + 1] - v[i + 2];
            if spacing <= tolerance(v[0], v.len()) {
                return Err(Error::Validation(
                    "dynamic rank test denominator is unresolved".into(),
                ));
            }
            ratios.push((v[i] - v[i + 1]) / spacing);
        }
        let statistic = ratios.iter().copied().fold(0., f64::max);
        let critical_value = super::choice::critical(test)?;
        Ok(DynamicRankFit {
            test: test.clone(),
            ratios,
            statistic,
            reject: statistic > critical_value,
            critical_value,
        })
    }
}
