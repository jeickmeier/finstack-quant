//! Recursions in observable units, with the entire latent history retained.
//! Process the burn-in prefix exactly like retained dates so lagged
//! responses and initial forecast errors survive the observation cutoff.

use super::{Simulation, TimeCycle, TimeDesign, TimeTransition, TimeWeights, pairs};
use crate::{
    TransferSpec, check_finite,
    conditional_variance::{standardize, variance_path},
    seasonal_arima::multiply,
    transfer,
};
use finstack_quant_core::{
    Result,
    math::{
        elementary::{cos, exp},
        special_functions::{logistic, norm_cdf},
        summation::neumaier_sum,
    },
};
use std::f64::consts::TAU;

fn lag(coefficients: &[f64], series: &[f64]) -> Result<f64> {
    neumaier_sum(
        coefficients
            .iter()
            .zip(series.iter().rev())
            .map(|(a, x)| a * x),
    )
}

fn feedback(c: TimeCycle) -> Vec<f64> {
    vec![2. * c.modulus * cos(TAU / c.period), -c.modulus * c.modulus]
}

fn stationary(
    ar: Vec<f64>,
    ma: Vec<f64>,
    intercept: f64,
    sigma: f64,
    errors: impl Iterator<Item = f64>,
) -> Result<Simulation> {
    let mut numerator = vec![1.];
    numerator.extend(&ma);
    let target = transfer(&TransferSpec {
        ar: ar.clone(),
        numerator,
        variance: sigma * sigma,
        frequency: (0..=128).map(|i| f64::from(i) / 256.).collect(),
    })?;
    let mut out = Simulation::default();
    let mut history = Vec::new();
    let mut shocks = Vec::new();
    let mut response = Vec::new();
    for e in errors {
        let shock = sigma * e;
        let y = intercept + lag(&ar, &history)? + shock + lag(&ma, &shocks)?;
        let j = history.len();
        let impact = if j == 0 {
            1.
        } else {
            ma.get(j - 1).copied().unwrap_or_default()
        };
        response.push(impact + lag(&ar, &response)?);
        history.push(y);
        shocks.push(shock);
        out.values.push(vec![y]);
    }
    out.truth.insert("frequency".into(), target.frequency);
    out.truth.insert("spectrum".into(), target.density);
    out.truth.insert("ar".into(), ar);
    out.truth.insert("ma".into(), ma);
    out.truth.insert("stationary".into(), history);
    out.truth.insert("impulse".into(), response);
    out.truth.insert("shock".into(), shocks);
    Ok(out)
}

fn equation(
    offset: &[f64],
    a: &[Vec<f64>],
    x: &[f64],
    b: &[Vec<f64>],
    z: &[f64],
) -> Result<Vec<f64>> {
    offset
        .iter()
        .zip(a)
        .zip(b)
        .map(|((&c, left), right)| {
            neumaier_sum(
                [c].into_iter().chain(
                    left.iter()
                        .zip(x)
                        .chain(right.iter().zip(z))
                        .map(|(a, x)| a * x),
                ),
            )
        })
        .collect()
}

fn midas_weights(weights: &TimeWeights, ratio: usize) -> Result<Vec<f64>> {
    Ok(match weights {
        TimeWeights::Sum => vec![1.; ratio],
        TimeWeights::Average => vec![1. / ratio as f64; ratio],
        TimeWeights::Fixed { values } => values.clone(),
        TimeWeights::ExpAlmon {
            length,
            coefficients,
        } => {
            let mut v: Vec<_> = (0..*length)
                .map(|i| {
                    coefficients
                        .iter()
                        .rev()
                        .fold(0., |p, c| (p + c) * i as f64)
                })
                .collect();
            check_finite(&v)?;
            let peak = v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let sum = neumaier_sum(v.iter().map(|x| exp(x - peak)))?;
            for a in &mut v {
                *a = exp(*a - peak) / sum;
            }
            v
        }
    })
}

fn midas(
    ratio: usize,
    rho: f64,
    weights: &TimeWeights,
    slope: f64,
    sigma: f64,
    z: &[Vec<f64>],
) -> Result<Simulation> {
    let mut out = Simulation::default();
    let w = midas_weights(weights, ratio)?;
    // Express the window as independent innovations plus its oldest level.
    // This sum of squares avoids cancellation for nearly persistent drivers.
    let mut loading = 0.;
    let variance = neumaier_sum(w.iter().enumerate().map(|(j, a)| {
        loading = a + rho * loading;
        if j + 1 == w.len() {
            loading * loading / ((1. - rho) * (1. + rho))
        } else {
            loading * loading
        }
    }))?;
    out.push("aggregate_variance", variance);
    let mut history = Vec::with_capacity(z.len() * ratio);
    let mut x = 0.;
    for row in z {
        for e in &row[..ratio] {
            x = rho * x + e;
            history.push(x);
        }
        let aggregate = lag(&w, &history)?;
        let mut values = history[history.len() - ratio..].to_vec();
        values.push(slope * aggregate + sigma * row[ratio]);
        out.values.push(values);
        out.push("aggregate", aggregate);
    }
    out.truth.insert("weights".into(), w);
    Ok(out)
}

fn switching(
    intercept: [f64; 2],
    ar: [f64; 2],
    sigma: [f64; 2],
    transition: TimeTransition,
    z: &[Vec<f64>],
) -> Result<Simulation> {
    let mut upper = matches!(transition, TimeTransition::Markov { upper: true, .. });
    let mut y = 0.;
    let mut out = Simulation::default();
    for row in z {
        let weight = match transition {
            TimeTransition::Markov { stay, .. } => {
                let p = stay[usize::from(upper)];
                if p < 1. && norm_cdf(row[0])? >= p {
                    upper = !upper;
                }
                f64::from(upper)
            }
            TimeTransition::Threshold { threshold } => f64::from(y > threshold),
            TimeTransition::Smooth {
                center,
                speed,
                exponential,
            } => {
                let d = y - center;
                if exponential {
                    1. - exp(-speed * d * d)
                } else {
                    logistic(speed * d)?
                }
            }
        };
        let blend = |a: [f64; 2]| (1. - weight) * a[0] + weight * a[1];
        let mean = blend(intercept) + blend(ar) * y;
        y = mean + blend(sigma) * row[row.len() - 1];
        out.values.push(vec![y]);
        out.push("upper", weight);
        out.push("conditional_mean", mean);
    }
    Ok(out)
}

pub(in crate::generators) fn simulate(design: &TimeDesign, z: &[Vec<f64>]) -> Result<Simulation> {
    use TimeDesign::*;
    let mut out = Simulation::default();
    match design {
        Arima {
            ar,
            ma,
            seasonal_ar,
            seasonal_ma,
            d,
            period,
            intercept,
            sigma,
        } => {
            let a = multiply(ar, seasonal_ar, *period, -1.);
            let b = multiply(ma, seasonal_ma, *period, 1.);
            out = stationary(a, b, *intercept, *sigma, z.iter().map(|r| r[0]))?;
            for _ in 0..*d {
                let mut level = 0.;
                for row in &mut out.values {
                    level += row[0];
                    row[0] = level;
                }
            }
        }
        Ar2Peak { cycle } => {
            out = stationary(
                feedback(*cycle),
                vec![],
                0.,
                cycle.sigma,
                z.iter().map(|r| r[0]),
            )?
        }
        TrendCycle {
            drift,
            trend_sigma,
            cycle,
            noise_sigma,
        } => {
            let a = feedback(*cycle);
            let mut trend = 0.;
            let mut cycles = Vec::new();
            for r in z {
                trend += drift + trend_sigma * r[0];
                let c = lag(&a, &cycles)? + cycle.sigma * r[1];
                let noise = noise_sigma * r[2];
                cycles.push(c);
                out.push("trend", trend);
                out.push("noise", noise);
                out.values.push(vec![trend + c + noise]);
            }
            out.truth.insert("cycle".into(), cycles);
            out.truth.insert("ar".into(), a);
        }
        LaggedPair { lag, gain, sigma } => {
            for (i, r) in z.iter().enumerate() {
                let signal = i.checked_sub(*lag).map_or(0., |t| gain * z[t][0]);
                out.values.push(vec![r[0], signal + sigma * r[1]]);
                out.push("signal", signal);
            }
        }
        StateSpace {
            initial,
            transition,
            process,
            measurement,
            noise,
            drift,
            offset,
        } => {
            let mut x = initial.clone();
            let mut states = Vec::with_capacity(x.len() * z.len());
            for r in z {
                let (u, v) = r.split_at(process[0].len());
                x = equation(drift, transition, &x, process, u)?;
                states.extend_from_slice(&x);
                out.values
                    .push(equation(offset, measurement, &x, noise, v)?);
            }
            out.truth.insert("state".into(), states);
        }
        UnitRootPair { pair } => out = pairs::simulate(*pair, z)?,
        Ardl {
            ar,
            weights,
            negative,
            rho,
            intercept,
            sigma,
        } => {
            let mut x = 0.;
            let (mut a, mut b) = (0., 0.);
            let mut driver = vec![];
            let mut falling = vec![];
            let mut y = vec![];
            for r in z {
                let next = rho * x + r[0];
                let change = next - x;
                x = next;
                a += change.max(0.);
                b += change.min(0.);
                driver.push(if negative.is_some() { a } else { x });
                falling.push(b);
                let mut mean = intercept + lag(ar, &y)? + lag(weights, &driver)?;
                if let Some(w) = negative {
                    mean += lag(w, &falling)?;
                }
                out.push("conditional_mean", mean);
                let response = mean + sigma * r[1];
                y.push(response);
                out.values.push(vec![x, response]);
            }
            let scale = 1. - neumaier_sum(ar.iter().copied())?;
            out.push("long_run", neumaier_sum(weights.iter().copied())? / scale);
            if let Some(w) = negative {
                out.push("long_run", neumaier_sum(w.iter().copied())? / scale);
                out.truth.insert("positive".into(), driver);
                out.truth.insert("negative".into(), falling);
            }
        }
        Pmg {
            slope,
            adjustment,
            impact,
            sigma,
        } => {
            let mut state = vec![0.; 2 * adjustment.len()];
            let mut spread = Vec::with_capacity(z.len() * adjustment.len());
            for r in z {
                for (j, pair) in state.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                    let error = pair[1] - slope * pair[0];
                    pair[1] +=
                        adjustment[j] * error + impact[j] * r[2 * j] + sigma[j] * r[2 * j + 1];
                    pair[0] += r[2 * j];
                    spread.push(pair[1] - slope * pair[0]);
                }
                out.values.push(state.clone());
            }
            out.truth.insert("spread".into(), spread);
            out.push("long_run", *slope);
        }
        Garch {
            mean,
            initial_variance,
            omega,
            model,
            distribution,
        } => {
            let innovations = standardize(*distribution, z)?;
            let variance = variance_path(
                model,
                *distribution,
                *omega,
                *initial_variance,
                &innovations,
            )?;
            out.values = variance
                .iter()
                .zip(&innovations)
                .map(|(h, u)| vec![mean + h.sqrt() * u])
                .collect();
            out.truth.insert("standardized".into(), innovations);
            out.truth.insert("variance".into(), variance);
        }
        Sv {
            mean,
            rho,
            sigma,
            leverage,
            distribution,
        } => {
            let innovations = standardize(*distribution, z)?;
            let mut h = *mean;
            for (r, u) in z.iter().zip(&innovations) {
                let v = exp(h);
                if v <= 0. || !v.is_finite() {
                    return Err(finstack_quant_core::Error::Computation(
                        "unrepresentable SV variance".into(),
                    ));
                }
                out.push("variance", v);
                out.push("log_variance", h);
                out.values.push(vec![v.sqrt() * u]);
                let shock = leverage * r[0] + (1. - leverage * leverage).sqrt() * r[1];
                h = mean + rho * (h - mean) + sigma * shock;
            }
            out.truth.insert("standardized".into(), innovations);
        }
        Switching {
            intercept,
            ar,
            sigma,
            transition,
        } => out = switching(*intercept, *ar, *sigma, *transition, z)?,
        Midas {
            ratio,
            rho,
            weights,
            slope,
            sigma,
        } => out = midas(*ratio, *rho, weights, *slope, *sigma, z)?,
    }
    Ok(out)
}
