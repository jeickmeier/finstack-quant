//! Innovations form with a single exact observation. The same scalar gains
//! whiten the differenced target, each regressor and the deterministic term.
use super::{estimate::Dynamics, types::*};
use crate::{
    check_finite, ensure_finite_computation, linear_states::stationary_covariance, normal_critical,
    transform,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary,
        linalg::covariance_from_correlation,
        summation::{neumaier_sum, scaled_dot, scaled_dot_pairs},
    },
};

pub(super) struct Data {
    pub columns: Vec<Vec<f64>>,
    pub origin: f64,
    // Difference weights excluding the leading 1, oldest lag first to match the history.
    pub delta: Vec<f64>,
    pub burn: usize,
}

pub(super) fn prepare(s: &SarimaSpec, burn: usize, d: usize, seasonal_d: usize) -> Result<Data> {
    let mut polynomial = match d {
        0 => vec![1.],
        1 => vec![1., -1.],
        _ => vec![1., -2., 1.],
    };
    if seasonal_d == 1 {
        let n = polynomial.len();
        polynomial.resize(n + s.period, 0.);
        for j in (0..n).rev() {
            polynomial[j + s.period] -= polynomial[j];
        }
    }
    let difference = |v: &[f64]| -> Result<Vec<f64>> {
        let x = transform(v, 1 + d as u8)?;
        if seasonal_d == 0 {
            return Ok(x);
        }
        super::difference::seasonal_change(&x, s.period)
    };
    let mut columns = vec![difference(&s.y)?];
    // Translation by a constant lies in the profiled mean column. Remove
    // the offset before whitening so it cannot hide small innovations.
    let origin = if s.term != SarimaTerm::None && s.fixed.is_none() {
        let offset = columns[0][burn];
        for value in &mut columns[0] {
            *value -= offset;
        }
        check_finite(&columns[0])?;
        offset
    } else {
        0.
    };
    for j in 0..s.x.first().map_or(0, Vec::len) {
        columns.push(difference(&s.x.iter().map(|r| r[j]).collect::<Vec<_>>())?);
    }
    if s.term != SarimaTerm::None {
        columns.push(vec![1.; columns[0].len()]);
    }
    Ok(Data {
        columns,
        origin,
        delta: polynomial[1..].iter().rev().copied().collect(),
        burn,
    })
}

pub(super) struct Filtered {
    pub y: Vec<f64>,
    pub x: Vec<f64>,
    pub variance: Vec<f64>,
    pub log_det: f64,
    pub states: Vec<Vec<f64>>,
    pub covariance: Vec<f64>,
    pub sums: Vec<Vec<f64>>,
}

fn prior(model: &Dynamics, exact: bool) -> Result<Vec<f64>> {
    let k = model.shock.len();
    let mut noise = vec![0.; k * k];
    let mut transition = vec![0.; k * k];
    for i in 0..k {
        transition[i * k] = model.phi.get(i).copied().unwrap_or(0.);
        if i + 1 < k {
            transition[i * k + i + 1] = 1.;
        }
        noise[i * k + i] = model.shock[i] * model.shock[i];
        for j in 0..i {
            // A single shock implies perfect signed correlation. A rounded
            // outer product can cross the exact Cauchy–Schwarz boundary of
            // the stored marginals, so use Core's covariance conversion.
            let sign = model.shock[i].signum() * model.shock[j].signum();
            let cov = covariance_from_correlation(sign, noise[i * k + i], noise[j * k + j])?;
            noise[i * k + j] = cov;
            noise[j * k + i] = cov;
        }
    }
    if exact {
        stationary_covariance(&transition, &noise, k)
    } else {
        Ok(noise)
    }
}

fn advance(state: &mut [f64], phi: &[f64], observed: f64) {
    state.rotate_left(1);
    state[state.len() - 1] = 0.;
    for (v, a) in state.iter_mut().zip(phi) {
        *v += a * observed;
    }
}

pub(super) fn whiten(data: &Data, model: &Dynamics, exact: bool, retain: bool) -> Result<Filtered> {
    let k = model.shock.len();
    let burn = if exact { 0 } else { data.burn };
    let n = data.columns[0].len() - burn;
    let cols = data.columns.len();
    let mut out = Filtered {
        y: Vec::with_capacity(n),
        x: Vec::with_capacity(n * (cols - 1)),
        variance: Vec::with_capacity(n),
        log_det: 0.,
        states: vec![vec![0.; k]; cols],
        covariance: prior(model, exact)?,
        sums: Vec::new(),
    };
    // Condition on the common initial observations with all earlier shocks
    // zero. Only the last expanded AR lags affect the initial predictor.
    for (state, column) in out.states.iter_mut().zip(&data.columns) {
        for &v in &column[burn.saturating_sub(model.phi.len())..burn] {
            advance(state, &model.phi, v);
        }
    }
    let p = &mut out.covariance;
    let mut gain = vec![0.; k];
    for t in burn..data.columns[0].len() {
        let f = p[0];
        if !f.is_finite() || f <= 0. {
            return Err(Error::Computation(
                "SARIMA nonpositive innovation scale".into(),
            ));
        }
        let root = f.sqrt();
        out.log_det += elementary::log(f);
        out.variance.push(f);
        for (v, entry) in gain.iter_mut().zip(&p[..k]) {
            *v = *entry / f;
        }
        let mut sums = Vec::new();
        for (j, (state, column)) in out.states.iter_mut().zip(&data.columns).enumerate() {
            let e = column[t] - state[0];
            if j == 0 {
                out.y.push(e / root);
            } else {
                out.x.push(e / root);
            }
            for (v, g) in state.iter_mut().zip(&gain) {
                *v += e * g;
            }
            advance(state, &model.phi, column[t]);
            // 1' a / (1 - Σφ) is the sum of conditional forecasts from
            // this predictor onward in the companion innovations form.
            if retain {
                sums.push(neumaier_sum(state.iter().copied())? / model.denominator);
            }
        }
        if retain {
            out.sums.push(sums);
        }
        if exact {
            // The posterior first row and column are zero after conditioning
            // on y[t]. The companion shift then drops them. Update in place.
            for i in 0..k {
                for j in i..k {
                    let shifted = if j + 1 < k {
                        p[(i + 1) * k + j + 1] - gain[i + 1] * gain[j + 1] * f
                    } else {
                        0.
                    };
                    let v = shifted + model.shock[i] * model.shock[j];
                    p[i * k + j] = v;
                    p[j * k + i] = v;
                }
            }
        }
    }
    Ok(out)
}

// Subtract the fitted effect from history and add it back to forecasts.
fn adjust_level(level: f64, row: &[f64], slopes: &[f64], sign: f64) -> Result<f64> {
    if row.len() != slopes.len() {
        return Err(finstack_quant_core::InputError::DimensionMismatch.into());
    }
    let terms = row.iter().zip(slopes).map(|(&x, &b)| (sign * x, b));
    scaled_dot_pairs(terms.chain([(level, 1.)]))
}

pub(super) fn forecast(
    s: &SarimaSpec,
    data: &Data,
    model: &Dynamics,
    filtered: &Filtered,
    linear: &[f64],
    fit: &mut SarimaFit,
) -> Result<()> {
    let k = model.shock.len();
    let mut state = filtered.states[0].clone();
    for (i, value) in state.iter_mut().enumerate() {
        let terms = filtered.states[1..]
            .iter()
            .zip(linear)
            .map(|(column, b)| (-column[i], *b));
        *value = scaled_dot_pairs(terms.chain([(*value, 1.)]))?;
    }
    if fit.order.d == 1 && fit.order.seasonal_d == 0 {
        for sums in &filtered.sums {
            fit.beveridge_nelson
                .push(adjust_level(sums[0], &sums[1..], linear, -1.)?);
        }
        check_finite(&fit.beveridge_nelson)?;
    }
    let mut path = s.y.clone();
    for (value, row) in path.iter_mut().zip(&s.x) {
        *value = adjust_level(*value, row, &fit.regression, -1.)?;
    }
    let mut inverse = Vec::with_capacity(s.horizon);
    let mut row = vec![0.; k];
    let mut variance = 0.;
    let z = normal_critical(s.level)?;
    let lags = data.delta.len();
    for h in 0..s.horizon {
        let next = state[0];
        advance(&mut state, &model.phi, next);
        let changes = data
            .delta
            .iter()
            .zip(&path[path.len() - lags..])
            .map(|(a, b)| (-a, *b));
        let level = scaled_dot_pairs(changes.chain([(next, 1.), (fit.mean, 1.)]))?;
        path.push(level);
        let forecast = if s.future_x.is_empty() {
            level
        } else {
            adjust_level(level, &s.future_x[h], &fit.regression, 1.)?
        };
        // At horizon h, row maps the uncertain first forecast state into
        // levels. Each subsequent independent shock has response row * R.
        let direct = if h == 0 {
            1.
        } else {
            // At early horizons, only lags at or after the first forecast contribute.
            let count = h.min(lags);
            -scaled_dot(&data.delta[lags - count..], &inverse[h - count..])?
        };
        inverse.push(direct);
        // The companion state can include additional moving-average slots.
        let terms = row[..model.phi.len()]
            .iter()
            .copied()
            .zip(model.phi.iter().copied());
        let first = scaled_dot_pairs(terms.chain([(direct, 1.)]))?;
        row.rotate_right(1);
        row[0] = first;
        let mut initial = 0.;
        for (b, p) in row.iter().zip(filtered.covariance.chunks_exact(k)) {
            initial += b * scaled_dot(p, &row)?;
        }
        let v = ensure_finite_computation(
            (initial + variance) * fit.variance,
            "SARIMA forecast variance overflow",
        )?;
        if v <= 0. {
            return Err(Error::Computation(
                "SARIMA nonpositive forecast variance".into(),
            ));
        }
        let effect = scaled_dot(&row, &model.shock)?;
        variance += effect * effect;
        fit.forecasts.push(forecast);
        fit.forecast_variance.push(v);
        fit.lower.push(ensure_finite_computation(
            forecast - z * v.sqrt(),
            "SARIMA lower interval overflow",
        )?);
        fit.upper.push(ensure_finite_computation(
            forecast + z * v.sqrt(),
            "SARIMA upper interval overflow",
        )?);
    }
    Ok(())
}
