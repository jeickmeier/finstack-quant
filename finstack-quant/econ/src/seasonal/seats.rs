//! Canonical SEATS extraction for seasonal ARIMA models.
//! The aggregate differencing polynomial has coprime trend and seasonal
//! factors. Split its pseudo-spectrum by partial fractions and remove all
//! transferable white noise from both signals. Conditional expectation on
//! the finite sample is computed with diffuse initial signal levels.

use crate::{SarimaFit, SarimaTerm};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{atan2, cos, hypot, pow, powi, sin},
        linalg::{
            ColumnScaledDesign, RankCutoff, SvdOptions, cholesky_decomposition, cholesky_solve,
        },
    },
};
use nalgebra::{Complex, DMatrix};
use std::f64::consts::PI;

pub(super) fn convolve(a: &[f64], b: &[f64]) -> Vec<f64> {
    let mut result = vec![0.; a.len() + b.len() - 1];
    for (i, x) in a.iter().enumerate() {
        for (j, y) in b.iter().enumerate() {
            result[i + j] += x * y;
        }
    }
    result
}

// Nonnegative lags of P(B)P(F), where F advances one period.
fn autocov(p: &[f64]) -> Vec<f64> {
    (0..p.len())
        .map(|h| p.iter().zip(&p[h..]).map(|(a, b)| a * b).sum())
        .collect()
}

fn lag(a: &[f64], i: usize) -> f64 {
    a.get(i).copied().unwrap_or(0.)
}

fn product(a: &[f64], k: usize, j: usize) -> f64 {
    lag(a, k.abs_diff(j)) + if j > 0 { lag(a, k + j) } else { 0. }
}

fn solve(x: DMatrix<f64>, y: &[f64]) -> Result<Vec<f64>> {
    let d = ColumnScaledDesign::new(x, SvdOptions::thin(), RankCutoff::MaxDimEps { factor: 8. })?;
    Ok(d.solve(&DMatrix::from_column_slice(y.len(), 1, y))?
        .as_slice()
        .to_vec())
}

// The roots below are inverse polynomial roots. Work in the original lag
// and seasonal-lag coordinates separately, so seasonal clusters are intact.
fn roots(slopes: &[f64]) -> Result<Vec<Complex<f64>>> {
    let end = slopes.iter().rposition(|v| *v != 0.).map_or(0, |i| i + 1);
    if end == 0 {
        return Ok(vec![]);
    }
    let spec = crate::VarSpec {
        names: vec!["series".into()],
        lags: end,
        intercept: false,
        horizon: 0,
    };
    Ok(
        crate::series::var::companion_roots(&slopes[..end], &[1.], &spec)?
            .as_slice()
            .to_vec(),
    )
}

struct Factors {
    trend: Vec<f64>,
    seasonal: Vec<f64>,
    transitory: Vec<f64>,
}

fn append(p: &mut Vec<f64>, factor: &[f64]) {
    *p = convolve(p, factor);
}

// SEATS root allocation, with fixed trend cutoff 0.5, seasonal cutoff
// 0.8 (0.9 for an isolated negative real root), and two-degree tolerance.
// Complex pairs not associated with a seasonal harmonic go to transitory.
fn factors(model: &SarimaFit) -> Result<Factors> {
    let mut f = Factors {
        trend: vec![1.],
        seasonal: vec![1.],
        transitory: vec![1.],
    };
    let s = model.period;
    for z in roots(&model.seasonal_ar)? {
        if z.im < 0. {
            continue;
        }
        if z.im == 0. && z.re > 0. && (model.order.seasonal_d == 1 || z.re > 0.2) {
            let r = pow(z.re, 1. / s as f64);
            append(&mut f.trend, &[1., -r]);
            append(
                &mut f.seasonal,
                &(0..s).map(|i| powi(r, i as i32)).collect::<Vec<_>>(),
            );
        } else {
            let mut polynomial = vec![0.; s + 1];
            polynomial[0] = 1.;
            if z.im == 0. {
                polynomial[s] = -z.re;
            } else {
                polynomial[s] = -2. * z.re;
                polynomial.resize(2 * s + 1, 0.);
                polynomial[2 * s] = z.re * z.re + z.im * z.im;
            }
            append(&mut f.transitory, &polynomial);
        }
    }
    let roots = roots(&model.ar)?;
    let seasonal_pair = |z: &Complex<f64>| {
        let angle = atan2(z.im.abs(), z.re);
        let spacing = 2. * PI / s as f64;
        let harmonic = (angle / spacing).round();
        harmonic >= 1. && (angle - harmonic * spacing).abs() <= PI / 90. && hypot(z.re, z.im) > 0.8
    };
    let isolated = model.order.seasonal_d == 0
        && f.seasonal.len() == 1
        && !roots.iter().any(|z| z.im > 0. && seasonal_pair(z));
    let boundary = if isolated { 0.9 } else { 0.8 };
    for z in roots {
        if z.im < 0. {
            continue;
        }
        if z.im > 0. {
            let polynomial = [1., -2. * z.re, z.re * z.re + z.im * z.im];
            if seasonal_pair(&z) {
                append(&mut f.seasonal, &polynomial);
            } else {
                append(&mut f.transitory, &polynomial);
            }
        } else {
            let group = if z.re >= 0.5 {
                &mut f.trend
            } else if z.re <= -boundary {
                &mut f.seasonal
            } else {
                &mut f.transitory
            };
            append(group, &[1., -z.re]);
        }
    }
    if model.order.seasonal_d == 0 && f.seasonal.len() == 1 {
        return Err(Error::Validation(
            "SEATS requires a seasonal pole in the selected SARIMA model".into(),
        ));
    }
    let full = convolve(&convolve(&f.trend, &f.seasonal), &f.transitory);
    for i in 1..=model.expanded_ar.len() {
        let error = lag(&full, i) + model.expanded_ar[i - 1];
        if !error.is_finite() || error.abs() > 1e-9 * (1. + model.expanded_ar[i - 1].abs()) {
            return Err(Error::Computation(
                "SEATS AR factors do not reconstruct the selected model".into(),
            ));
        }
    }
    Ok(f)
}

fn power(p: &[f64], w: f64) -> f64 {
    let (c, s) = (cos(w), sin(w));
    let (r, i) = p
        .iter()
        .rev()
        .fold((0., 0.), |(r, i), &v| (v + c * r - s * i, s * r + c * i));
    r * r + i * i
}

fn spectrum(g: &[f64], w: f64) -> f64 {
    // Clenshaw evaluation of g_0 + 2 sum g_j cos(j*w).
    let c = cos(w);
    let (mut a, mut b) = (0., 0.);
    for &v in g[1..].iter().rev() {
        (a, b) = (v + 2. * c * a - b, a);
    }
    g[0] + 2. * (c * a - b)
}

fn minimum(f: impl Fn(f64) -> f64) -> Result<f64> {
    let step = PI / 4096.;
    let grid = (0..=4096).map(|i| f(i as f64 * step)).collect::<Vec<_>>();
    let mut value = grid.iter().copied().fold(f64::INFINITY, f64::min);
    for (j, triple) in grid.windows(3).enumerate() {
        if triple[1] > triple[0] || triple[1] >= triple[2] {
            continue;
        }
        let mut a = j as f64 * step;
        let mut b = a + 2. * step;
        for _ in 0..55 {
            let d = (b - a) / 3.;
            if f(a + d) < f(b - d) {
                b -= d;
            } else {
                a += d;
            }
        }
        value = value.min(f((a + b) * 0.5));
    }
    crate::ensure_finite_computation(value, "SEATS spectrum minimum is nonfinite")
}

fn canonical(num: &[f64], den: &[f64]) -> Result<(Vec<f64>, f64)> {
    if num.is_empty() {
        return Ok((vec![0.], 0.));
    }
    let floor = minimum(|w| {
        let d = power(den, w);
        if d <= 1e-20 {
            f64::INFINITY
        } else {
            spectrum(num, w) / d
        }
    })?;
    let mut out = num.to_vec();
    out.push(0.);
    for (x, d) in out.iter_mut().zip(autocov(den)) {
        *x -= floor * d;
    }
    Ok((out, floor))
}

struct Signals {
    trend: Vec<f64>,
    seasonal: Vec<f64>,
    irregular: Vec<f64>,
}

// Use the third fraction for both the stationary transitory component and
// irregular noise. This permits an improper aggregate rational spectrum
// (MA degree greater than AR degree) without truncating its polynomial tail.
fn split(at: &[f64], as_: &[f64], ac: &[f64], ma: &[f64]) -> Result<Signals> {
    let (t, s) = (at.len() - 1, as_.len() - 1);
    let n = ma.len().max(t + s + ac.len());
    let gt = autocov(&convolve(as_, ac));
    let gs = autocov(&convolve(at, ac));
    let gc = autocov(&convolve(at, as_));
    let x = DMatrix::from_fn(n, n, |k, j| {
        if j < t {
            product(&gt, k, j)
        } else if j < t + s {
            product(&gs, k, j - t)
        } else {
            product(&gc, k, j - t - s)
        }
    });
    let mut rhs = ma.to_vec();
    rhs.resize(n, 0.);
    let weights = solve(x, &rhs)?;
    let (trend, a) = canonical(&weights[..t], at)?;
    let (seasonal, b) = canonical(&weights[t..t + s], as_)?;
    let mut irregular = weights[t + s..].to_vec();
    for (v, c) in irregular.iter_mut().zip(autocov(ac)) {
        *v += (a + b) * c;
    }
    let floor = minimum(|w| spectrum(&irregular, w))?;
    if floor < -1e-9 * ma[0] {
        return Err(Error::Computation(
            "inadmissible SEATS model, negative canonical irregular variance".into(),
        ));
    }
    irregular[0] -= floor.min(0.);
    // The decomposition must reproduce every aggregate Laurent coefficient,
    // including high MA lags. Near-coincident roots can spoil the split even
    // when the least-squares solve itself reports full rank.
    for (k, &target) in rhs.iter().enumerate() {
        let implied = finstack_quant_core::math::summation::neumaier_sum(
            [(&trend, &gt), (&seasonal, &gs), (&irregular, &gc)]
                .into_iter()
                .flat_map(|(num, other)| {
                    num.iter()
                        .enumerate()
                        .map(move |(j, x)| x * product(other, k, j))
                }),
        )?;
        if (implied - target).abs() > 2e-8 * ma[0] {
            return Err(Error::Computation(
                "SEATS component spectra failed aggregate reconstruction".into(),
            ));
        }
    }
    Ok(Signals {
        trend,
        seasonal,
        irregular,
    })
}

// Stationary covariance for symmetric numerator N and denominator |A|².
// In A(B) gamma = N(B)/A(F), the nonnegative-lag RHS is obtained by
// backward substitution. Solve the p+1 Yule-Walker equations, then recurse.
fn stationary(num: &[f64], ar: &[f64], n: usize) -> Result<Vec<f64>> {
    let p = ar.len() - 1;
    if p == 0 {
        return Ok(num.to_vec());
    }
    let mut rhs = num.to_vec();
    rhs.resize(num.len().max(p + 1), 0.);
    for h in (0..rhs.len()).rev() {
        let higher = ar[1..]
            .iter()
            .zip(&rhs[h + 1..])
            .map(|(a, b)| a * b)
            .sum::<f64>();
        rhs[h] -= higher;
    }
    let mut x = DMatrix::<f64>::zeros(p + 1, p + 1);
    for i in 0..=p {
        for (j, &a) in ar.iter().enumerate() {
            x[(i, i.abs_diff(j))] += a;
        }
    }
    let mut g = solve(x, &rhs[..=p])?;
    while g.len() < n {
        let next = lag(&rhs, g.len())
            - ar[1..]
                .iter()
                .zip(g.iter().rev())
                .map(|(a, b)| a * b)
                .sum::<f64>();
        g.push(next);
    }
    crate::check_finite(&g)?;
    Ok(g)
}

// Apply a lag polynomial or its transpose without materializing the matrix.
fn filter(p: &[f64], y: &[f64]) -> Vec<f64> {
    y.windows(p.len())
        .map(|row| row.iter().rev().zip(p).map(|(a, b)| a * b).sum())
        .collect()
}
fn covariance(g: &[f64], y: &[f64]) -> Vec<f64> {
    (0..y.len())
        .map(|i| {
            let start = (i + 1).saturating_sub(g.len());
            y[start..y.len().min(i + g.len())]
                .iter()
                .enumerate()
                .map(|(j, v)| v * g[i.abs_diff(j + start)])
                .sum()
        })
        .collect()
}

// Recover the trend's diffuse polynomial by matching seasonal differences.
fn levels(
    at: &[f64],
    as_: &[f64],
    et: &[f64],
    es: &[f64],
    y: &[f64],
    irregular: &[f64],
) -> Result<Vec<f64>> {
    let t = at.len() - 1;
    if t == 0 {
        return Ok(et.to_vec());
    }
    let mut trend = vec![0.; y.len()];
    for (i, x) in et.iter().enumerate() {
        trend[i + t] = x - at[1..]
            .iter()
            .zip(trend[i..i + t].iter().rev())
            .map(|(c, v)| c * v)
            .sum::<f64>();
    }
    let residual: Vec<_> = y
        .iter()
        .zip(&trend)
        .zip(irregular)
        .map(|((v, x), z)| v - x - z)
        .collect();
    let rhs: Vec<_> = filter(as_, &residual)
        .iter()
        .zip(es)
        .map(|(x, e)| x - e)
        .collect();
    let basis = |i: usize, k: usize| powi(i as f64 / y.len() as f64, k as i32);
    let design = DMatrix::from_fn(rhs.len(), t, |i, k| {
        (0..as_.len()).map(|j| basis(i + j, k)).sum()
    });
    let coeff = solve(design, &rhs)?;
    for (i, v) in trend.iter_mut().enumerate() {
        *v += coeff
            .iter()
            .enumerate()
            .map(|(k, c)| c * basis(i, k))
            .sum::<f64>();
    }
    Ok(trend)
}

pub(super) fn extract(
    y: &[f64],
    model: &SarimaFit,
    term: SarimaTerm,
) -> Result<(Vec<f64>, Vec<f64>, Vec<f64>)> {
    let order = model.order;
    let s = model.period;
    let mut at = vec![1.];
    for _ in 0..order.d + order.seasonal_d {
        append(&mut at, &[1., -1.]);
    }
    let as_ = vec![1.; if order.seasonal_d == 0 { 1 } else { s }];
    let a = convolve(&at, &as_);
    let m = y
        .len()
        .checked_sub(a.len() - 1)
        .filter(|m| *m > 0)
        .ok_or_else(|| Error::Validation("SEATS requires data beyond differencing".into()))?;
    let width = (model.expanded_ar.len() + a.len()).max(model.expanded_ma.len() + 1);
    crate::check_work(
        m.saturating_pow(3)
            .saturating_add(width.saturating_pow(3).saturating_mul(5)),
        "SEATS finite-sample smoothing",
    )?;
    crate::check_workspace(
        m.saturating_pow(2)
            .saturating_mul(3)
            .saturating_add(width.saturating_pow(2).saturating_mul(12)),
    )?;
    let f = factors(model)?;
    let mut ma = vec![1.];
    ma.extend(&model.expanded_ma);
    let g = autocov(&ma);
    let signals = split(
        &convolve(&at, &f.trend),
        &convolve(&as_, &f.seasonal),
        &f.transitory,
        &g,
    )?;
    let mut ar = vec![1.];
    ar.extend(model.expanded_ar.iter().map(|x| -x));
    let g = stationary(&g, &ar, m)?;
    let mean = match term {
        SarimaTerm::None => 0.,
        SarimaTerm::Intercept | SarimaTerm::Drift => model.mean,
    };
    let dy = filter(&a, y)
        .into_iter()
        .map(|v| v - mean)
        .collect::<Vec<_>>();
    let gamma: Vec<_> = (0..m * m)
        .map(|i| lag(&g, (i / m).abs_diff(i % m)))
        .collect();
    let chol = cholesky_decomposition(&gamma, m)?;
    let mut w = vec![0.; m];
    cholesky_solve(&chol, &dy, &mut w)?;
    // Transposed lag filters scatter the weights backwards, equivalent to
    // convolution with the reversed lag polynomial. The common shock
    // variance cancels between the covariance and inverse covariance.
    let adj = |p: &[f64]| convolve(&w, &p.iter().rev().copied().collect::<Vec<_>>());
    let mut et = covariance(&stationary(&signals.trend, &f.trend, y.len())?, &adj(&as_));
    for v in &mut et {
        *v += mean / as_.len() as f64;
    }
    let es = covariance(
        &stationary(&signals.seasonal, &f.seasonal, y.len())?,
        &adj(&at),
    );
    let irregular = covariance(
        &stationary(&signals.irregular, &f.transitory, y.len())?,
        &adj(&a),
    );
    let trend = levels(&at, &as_, &et, &es, y, &irregular)?;
    let seasonal: Vec<_> = y
        .iter()
        .zip(&trend)
        .zip(&irregular)
        .map(|((v, t), i)| v - t - i)
        .collect();
    // Recombination alone is automatic because seasonal is a residual.
    // Its transformed path must independently match the covariance projection.
    let scale = crate::max_abs(y)
        .max(crate::max_abs(&trend))
        .max(crate::max_abs(&seasonal))
        .max(crate::max_abs(&irregular));
    if filter(&as_, &seasonal)
        .iter()
        .zip(&es)
        .any(|(v, e)| !v.is_finite() || !e.is_finite() || (v - e).abs() > 2e-8 * scale)
    {
        return Err(Error::Computation(
            "SEATS seasonal signal does not satisfy the finite-sample projection".into(),
        ));
    }
    Ok((trend, seasonal, irregular))
}
