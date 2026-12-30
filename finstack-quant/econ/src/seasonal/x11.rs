//! Additive X-11 on the regression-adjusted scale. Model extension and
//! asymmetric endpoint weights share the same interior linear filters.

use super::{SeasonalMethod, SeasonalSpec, X11Diagnostics, X11Spec};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{exp, log},
        summation::neumaier_sum,
    },
};
use std::f64::consts::FRAC_PI_4;

pub(super) fn controls(s: &SeasonalSpec) -> Result<X11Spec> {
    let p = s.period;
    let Some(c) = s.x11 else {
        return Ok(X11Spec {
            asymmetric: false,
            seasonal_span: Some(5),
            trend_span: Some(p + 1),
            sigma: None,
        });
    };
    if s.method != SeasonalMethod::X11
        || c.seasonal_span.is_some_and(|k| !matches!(k, 3 | 5 | 9))
        || c.trend_span
            .is_some_and(|k| !matches!((p, k), (4, 5 | 7) | (12, 9 | 13 | 23)))
        || c.sigma
            .is_some_and(|[a, b]| !(a > 0. && a < b && b.is_finite()))
    {
        return Err(Error::Validation(
            "invalid X-11 seasonal span, Henderson length, sigma limits or extraction method"
                .into(),
        ));
    }
    Ok(c)
}

// Musgrave minimum-revision end weights. The omitted mass is redistributed
// uniformly, then a centered linear correction trades slope bias against
// variance. The resulting weights preserve constants on both boundaries.
fn smooth(x: &[f64], weights: &[f64], step: usize, noise: f64) -> Vec<f64> {
    let half = weights.len() / 2;
    let sum = weights.iter().sum::<f64>();
    (0..x.len())
        .map(|i| {
            let first = half.saturating_sub(i / step);
            let last = half + half.min((x.len() - 1 - i) / step);
            let n = (last - first + 1) as f64;
            let center = (first + last) as f64 / 2.;
            let mut mass = 0.;
            let mut moment = 0.;
            if first > 0 || last + 1 < weights.len() {
                for (j, w) in weights.iter().enumerate() {
                    if j < first || j > last {
                        mass += w;
                        moment += (j as f64 - center) * w;
                    }
                }
            }
            let slope = moment / (n * (n * n - 1.) / 12. + FRAC_PI_4 * noise * noise);
            (first..=last)
                .map(|j| {
                    let weight = weights[j] + mass / n + (j as f64 - center) * slope;
                    x[i + j * step - half * step] * weight
                })
                .sum::<f64>()
                / sum
        })
        .collect()
}

fn difference(x: &[f64], y: &[f64]) -> Vec<f64> {
    x.iter().zip(y).map(|(a, b)| a - b).collect()
}

fn henderson(x: &[f64], span: usize) -> Vec<f64> {
    let half = span as i32 / 2;
    let sq = |x: i32| f64::from(x * x);
    let weights: Vec<_> = (-half..=half)
        .map(|j| {
            (sq(half + 1) - sq(j))
                * (sq(half + 2) - sq(j))
                * (sq(half + 3) - sq(j))
                * (3. * sq(half + 2) - 11. * sq(j) - 16.)
        })
        .collect();
    let noise = match span {
        5 => 0.001,
        9 => 1.,
        13 => 3.5,
        _ => 4.5,
    };
    smooth(x, &weights, 1, noise)
}

fn annual(x: &[f64], p: usize, asymmetric: bool) -> Vec<f64> {
    let mut w = vec![1.; p + 1];
    w[0] = 0.5;
    w[p] = 0.5;
    let mut result = smooth(x, &w, 1, 3.5);
    if !asymmetric {
        // At the outer edge of a model extension use the nearest complete
        // year. A partial year can create a spurious irregular even for a
        // perfectly repeating seasonal pattern and bias its second moment.
        let h = p / 2;
        let end = x.len() - h;
        let first = result[h];
        let last = result[end - 1];
        result[..h].fill(first);
        result[end..].fill(last);
    }
    result
}

fn factors(si: &[f64], p: usize, k: usize, asymmetric: bool) -> Vec<f64> {
    let mut w = vec![3.; k + 2];
    w[..2].copy_from_slice(&[1., 2.]);
    w[k..].copy_from_slice(&[2., 1.]);
    let raw = smooth(si, &w, p, 9.5);
    difference(&raw, &annual(&raw, p, asymmetric))
}

fn movement(x: &[f64]) -> f64 {
    x.windows(2).map(|pair| (pair[1] - pair[0]).abs()).sum()
}

fn ratio(num: f64, den: f64) -> Option<f64> {
    let r = num / den;
    r.is_finite().then_some(r)
}

// Seven-year seasonal means, padding each year's subseries by the
// corresponding first and last three-observation averages.
fn msr(si: &[f64], p: usize) -> Option<f64> {
    let mut noise = 0.;
    let mut signal = 0.;
    for j in 0..p {
        let x: Vec<_> = si[j..].iter().step_by(p).copied().collect();
        let n = x.len();
        let mut z = vec![x[..3].iter().sum::<f64>() / 3.; 3];
        z.extend(&x);
        z.extend([x[n - 3..].iter().sum::<f64>() / 3.; 3]);
        let s: Vec<_> = z.windows(7).map(|r| r.iter().sum::<f64>() / 7.).collect();
        let scale = n as f64 / (n - 1) as f64;
        noise += movement(&difference(&x, &s)) * scale;
        signal += movement(&s) * scale;
    }
    ratio(noise, signal)
}

fn seasonal_span(mut si: &[f64], p: usize) -> (usize, Option<f64>) {
    for removed in 0..=5 {
        let r = msr(si, p);
        let Some(v) = r else { return (9, None) };
        if v < 2.5 {
            return (3, r);
        }
        if v > 6.5 {
            return (9, r);
        }
        if (v > 3.5 && v < 5.5) || removed == 5 || si.len() < 5 * p {
            return (5, r);
        }
        si = &si[..si.len() - p];
    }
    (5, None)
}

fn trend_span(adjusted: &[f64], trend: &[f64], p: usize) -> (usize, Option<f64>) {
    let r = ratio(movement(&difference(adjusted, trend)), movement(trend));
    let span = match r {
        Some(v) if v < 1. && p == 12 => 9,
        Some(v) if v < 3.5 => p + 1,
        _ if p == 12 => 23,
        _ => 7,
    };
    (span, r)
}

// Estimate a local RMS about the additive neutral value, exclude the
// first round of full extremes, then recompute with the retained rows.
fn weights(irregular: &[f64], p: usize, limits: [f64; 2]) -> Vec<f64> {
    let [low, high] = limits;
    let n = irregular.len();
    let width = n.min(5 * p);
    let mut accepted = vec![true; n];
    let mut result = vec![1.; n];
    for _ in 0..2 {
        for year in (0..n).step_by(p) {
            let start = year.saturating_sub(2 * p).min(n - width);
            let mut count = 0;
            let mut sum = 0.;
            for j in start..start + width {
                if accepted[j] {
                    sum += irregular[j] * irregular[j];
                    count += 1;
                }
            }
            let sigma = (sum / count.max(1) as f64).sqrt();
            for j in year..n.min(year + p) {
                let a = irregular[j].abs();
                result[j] = if a <= sigma * low {
                    1.
                } else if a >= sigma * high {
                    0.
                } else {
                    (high - a / sigma) / (high - low)
                };
            }
        }
        for (ok, &w) in accepted.iter_mut().zip(&result) {
            *ok = w > 0.;
        }
    }
    result
}

// Use nearest same-season full-weight neighbors. When fewer than four
// are available use the seasonal mean. Correct the SI only during filter
// estimation so extreme values return to the published irregular.
fn correct(si: &mut [f64], w: &[f64], p: usize) {
    for j in 0..p {
        let indices = (j..si.len()).step_by(p);
        let mean = indices.clone().map(|i| si[i]).sum::<f64>() / indices.clone().count() as f64;
        let full: Vec<_> = indices.clone().filter(|&i| w[i] >= 1.).collect();
        for i in indices {
            if w[i] >= 1. {
                continue;
            }
            let idx = full.partition_point(|&t| t < i);
            si[i] = if full.len() < 4 {
                mean
            } else {
                let start = idx.saturating_sub(2).min(full.len() - 4);
                let neighbors = full[start..start + 4].iter().map(|&k| si[k]).sum::<f64>();
                (neighbors + w[i] * si[i]) / (4. + w[i])
            };
        }
    }
}

pub(super) struct Extraction {
    pub trend: Vec<f64>,
    pub seasonal: Vec<f64>,
    pub irregular: Vec<f64>,
    pub diagnostics: X11Diagnostics,
}

// Thomson–Ozaki correction for the log-additive D12 trend (X-13 manual,
// §7.19). D8 minus the log seasonal component estimates the irregular
// *before* the last trend pass. Use the whole extraction span, including
// model extensions. The level seasonal smoother is distinct from D12's
// own Henderson filter. The opposite shift to D13 preserves D11.
fn log_bias(si: &[f64], seasonal: &[f64], p: usize) -> Result<Vec<f64>> {
    let square = neumaier_sum(si.iter().zip(seasonal).map(|(a, b)| {
        let v = a - b;
        v * v
    }))?;
    let shift = 0.5 * square / si.len() as f64;
    let levels: Vec<_> = seasonal.iter().copied().map(exp).collect();
    let mut factors = henderson(&levels, 2 * p - 1);
    for f in &mut factors {
        if *f <= 0. || !f.is_finite() {
            return Err(Error::Computation(
                "nonpositive or unresolved log-additive X-11 bias correction".into(),
            ));
        }
        *f = log(*f) + shift;
    }
    Ok(factors)
}

fn pass(series: &[f64], p: usize, n: usize, c: X11Spec, logged: bool) -> Result<Extraction> {
    let pad = (series.len() - n) / 2;
    let (y, begin) = if c.asymmetric {
        (&series[pad..pad + n], 0)
    } else {
        (series, pad)
    };
    let sample = begin..begin + n;
    let initial = annual(y, p, c.asymmetric);
    let mut si = difference(y, &initial);
    let mut preliminary = factors(&si, p, 3, c.asymmetric);
    if let Some(limits) = c.sigma {
        let w = weights(
            &difference(&si[sample.clone()], &preliminary[sample.clone()]),
            p,
            limits,
        );
        correct(&mut si[sample.clone()], &w, p);
        preliminary = factors(&si, p, 3, c.asymmetric);
    }
    let mut adjusted = difference(y, &preliminary);
    if c.sigma.is_some() {
        for i in sample.clone() {
            adjusted[i] = initial[i] + si[i] - preliminary[i];
        }
    }
    let pilot = henderson(&adjusted, p + 1);
    let (h, ic_ratio) = c.trend_span.map_or_else(
        || trend_span(&adjusted[sample.clone()], &pilot[sample.clone()], p),
        |k| (k, None),
    );
    let refined = if h == p + 1 {
        pilot
    } else {
        henderson(&adjusted, h)
    };
    let mut si = difference(y, &refined);
    let mut final_weights = vec![1.; n];
    if let Some(limits) = c.sigma {
        let s = factors(&si, p, 5, c.asymmetric);
        final_weights = weights(
            &difference(&si[sample.clone()], &s[sample.clone()]),
            p,
            limits,
        );
        correct(&mut si[sample.clone()], &final_weights, p);
    }
    let (k, msr) = c
        .seasonal_span
        .map_or_else(|| seasonal_span(&si[sample.clone()], p), |k| (k, None));
    let seasonal = factors(&si, p, k, c.asymmetric);
    let adjusted = difference(y, &seasonal);
    let mut clean = adjusted.clone();
    if c.sigma.is_some() {
        for i in sample.clone() {
            clean[i] = refined[i] + si[i] - seasonal[i];
        }
    }
    let mut trend = henderson(&clean, h);
    if logged {
        for (t, bias) in trend.iter_mut().zip(log_bias(&si, &seasonal, p)?) {
            *t += bias;
        }
    }
    let irregular = difference(&adjusted[sample.clone()], &trend[sample.clone()]);
    Ok(Extraction {
        trend: trend[sample.clone()].to_vec(),
        seasonal: seasonal[sample].to_vec(),
        irregular,
        diagnostics: X11Diagnostics {
            asymmetric: c.asymmetric,
            trend_span: h,
            seasonal_span: k,
            msr,
            ic_ratio,
            weights: final_weights,
        },
    })
}

// The B and C passes estimate irregulars for extreme weighting against
// original observations. The D pass chooses filters on the corrected data.
pub(super) fn extract(
    series: &[f64],
    p: usize,
    n: usize,
    c: X11Spec,
    logged: bool,
) -> Result<Extraction> {
    let Some(limits) = c.sigma else {
        return pass(series, p, n, c, logged);
    };
    let begin = (series.len() - n) / 2;
    let mut clean = series.to_vec();
    let mut retained = vec![1.; n];
    let provisional = X11Spec {
        seasonal_span: Some(5),
        trend_span: Some(p + 1),
        ..c
    };
    for _ in 0..2 {
        let estimate = pass(&clean, p, n, provisional, false)?;
        let irregular: Vec<_> = (0..n)
            .map(|j| series[begin + j] - estimate.trend[j] - estimate.seasonal[j])
            .collect();
        retained = weights(&irregular, p, limits);
        for j in 0..n {
            clean[begin + j] = series[begin + j] - (1. - retained[j]) * irregular[j];
        }
    }
    let mut result = pass(&clean, p, n, X11Spec { sigma: None, ..c }, logged)?;
    result.diagnostics.weights = retained;
    for j in 0..n {
        result.irregular[j] = series[begin + j] - result.trend[j] - result.seasonal[j];
    }
    Ok(result)
}
