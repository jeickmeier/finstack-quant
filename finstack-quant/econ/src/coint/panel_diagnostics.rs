//! Raw panel statistics. No lag row crosses a unit boundary.
//!
//! Compute within-unit changes before pooling residual moments or averaging unit
//! statistics. Preserve each unit’s contribution so the same aggregation can be replayed on
//! the resampled panel.

use super::{common::*, estimation::conditional, panel::PanelCointSpec, residual::pp};
use crate::{AdfRegression, JohansenSpec};
use finstack_quant_core::{
    Result,
    math::{
        special_functions::norm_cdf,
        summation::{neumaier_sum, scaled_dot},
    },
};

pub(super) struct Tests {
    pub names: Vec<&'static str>,
    pub values: Vec<f64>,
    pub unit_names: Vec<&'static str>,
    pub units: Vec<Vec<f64>>,
    pub lower: Vec<bool>,
    pub probabilities: Vec<Option<f64>>,
}

impl Tests {
    fn new(names: &[&'static str], unit_names: &[&'static str]) -> Self {
        Self {
            names: names.to_vec(),
            unit_names: unit_names.to_vec(),
            values: vec![],
            units: vec![],
            lower: vec![true; names.len()],
            probabilities: vec![None; names.len()],
        }
    }
    fn check(self) -> Result<Self> {
        crate::check_finite(self.values.iter().chain(self.units.iter().flatten()))?;
        Ok(self)
    }
}

// Partial out lags within each unit before pooling ADF products.
fn adf_rows(e: &[f64], lags: usize) -> Result<(Vec<f64>, Vec<f64>)> {
    let d = differences(e);
    let rows = d.len() - lags;
    let z = Mat::from_fn(rows, lags, |i, j| d[i + lags - j - 1]);
    Ok((partial(&z, &e[lags..d.len()])?, partial(&z, &d[lags..])?))
}

pub(super) fn pedroni(units: &[CointData], s: &PanelCointSpec) -> Result<Tests> {
    let mut out = Tests::new(
        &[
            "panel_v",
            "panel_rho",
            "panel_pp",
            "panel_adf",
            "group_rho",
            "group_pp",
            "group_adf",
        ],
        &["rho", "pp", "adf", "conditional_variance"],
    );
    out.lower[0] = false;
    let t = units[0].y.len() as f64;
    let n = units.len() as f64;
    let mut den = 0.;
    let mut num = 0.;
    let mut lr = 0.;
    let mut adf_den = 0.;
    let mut adf_num = 0.;
    let mut adf_var = 0.;
    for data in units {
        let z = levels(data, powers(s.regression));
        let ls = fit(&z, &data.y)?;
        let e = ls.residuals();
        check_spread(e, &data.y, s.regression != AdfRegression::None)?;
        let pp = pp(e, s.bandwidth, s.kernel)?;
        let mut innovations = data.difference();
        if s.regression != AdfRegression::None {
            centered(&mut innovations)?
        }
        let (_, l11) = conditional(&hac(&innovations, s.bandwidth, s.kernel)?)?;
        let (x, y) = adf_rows(e, s.lags)?;
        let d = positive(scaled_dot(&x, &x)?)?;
        let a = scaled_dot(&x, &y)?;
        let residuals: Vec<_> = y.iter().zip(&x).map(|(y, x)| y - (a / d) * x).collect();
        let v = positive(scaled_dot(&residuals, &residuals)? / residuals.len() as f64)?;
        out.units.push(vec![pp.za, pp.zt, a / (d * v).sqrt(), l11]);
        den += pp.denominator / l11;
        num += pp.numerator / l11;
        lr += pp.lrv / l11;
        adf_den += d / l11;
        adf_num += a / l11;
        adf_var += v / l11;
    }
    out.values = vec![
        t * t * n * n.sqrt() / den,
        t * n.sqrt() * num / den,
        num / (lr * den / n).sqrt(),
        adf_num / (adf_var * adf_den / n).sqrt(),
    ];
    for j in 0..3 {
        out.values
            .push(neumaier_sum(out.units.iter().map(|u| u[j]))? / n.sqrt());
    }
    out.check()
}

fn pooled_adf(residuals: &[Vec<f64>], lags: usize) -> Result<(f64, f64)> {
    let rows = residuals[0].len() - 1 - lags;
    let changes = residuals.iter().map(|u| differences(u)).collect::<Vec<_>>();
    let x = Mat::from_fn(rows * residuals.len(), lags + 1, |i, j| {
        let g = i / rows;
        let t = lags + i % rows;
        if j == 0 {
            residuals[g][t]
        } else {
            changes[g][t - j]
        }
    });
    let response = changes
        .iter()
        .flat_map(|u| u[lags..].iter().copied())
        .collect::<Vec<_>>();
    let fit = fit(&x, &response)?;
    let alpha = fit.coefficients()[0];
    let error =
        (gram_inverse(&fit)?[(0, 0)] * positive(fit.rss()?)? / fit.residual_dof() as f64).sqrt();
    Ok((alpha, alpha / error))
}

pub(super) fn kao(units: &[CointData], s: &PanelCointSpec) -> Result<Tests> {
    let mut out = Tests::new(
        &[
            "modified_df",
            "df",
            "adf",
            "unadjusted_modified_df",
            "unadjusted_df",
        ],
        &["df_alpha", "df_t", "adf_t"],
    );
    let t = units[0].y.len();
    let k = units[0].x[0].len();
    let n = units.len();
    let mut within = Mat::zeros(n * t, k + 1);
    let mut omega = Mat::zeros(k + 1, k + 1);
    let mut sigma = omega.clone();
    for (i, data) in units.iter().enumerate() {
        let mut z = data.levels();
        centered(&mut z)?;
        within.rows_mut(i * t, t).copy_from(&z);
        let dx = data.difference();
        omega += hac(&dx, s.bandwidth, s.kernel)?;
        sigma += dx.transpose() * dx / (t - 1) as f64;
    }
    let (_, lr) = conditional(&omega)?;
    let (_, sr) = conditional(&sigma)?;
    let ratio = sr / lr;
    let ls = fit(
        &within.columns(1, k).into_owned(),
        within.column(0).as_slice(),
    )?;
    let errors: Vec<_> = ls
        .residuals()
        .chunks_exact(t)
        .map(<[f64]>::to_vec)
        .collect();
    for (e, data) in errors.iter().zip(units) {
        check_spread(e, &data.y, true)?;
        let (a, df) = pooled_adf(std::slice::from_ref(e), 0)?;
        let (_, adf) = pooled_adf(std::slice::from_ref(e), s.lags)?;
        out.units.push(vec![a, df, adf]);
    }
    let (rho, df) = pooled_adf(&errors, 0)?;
    let (_, adf) = pooled_adf(&errors, s.lags)?;
    let n = n as f64;
    let modified = |r: f64| n.sqrt() * (t as f64 * rho + 3. * r) / (3. + 7.2 * r * r).sqrt();
    let adjusted = |stat: f64, r: f64| (stat + (1.5 * n * r).sqrt()) / (0.5 / r + 0.3 * r).sqrt();
    out.values = vec![
        modified(ratio),
        adjusted(df, ratio),
        adjusted(adf, ratio),
        modified(1.),
        adjusted(df, 1.),
    ];
    out.probabilities = out
        .values
        .iter()
        .map(|&v| norm_cdf(v).map(Some))
        .collect::<Result<_>>()?;
    out.check()
}

// Partial the lagged regressors and short-run dynamics out of both
// response and lagged outcome. The HAC scale ratio estimates alpha(1).
pub(super) fn westerlund(units: &[CointData], s: &PanelCointSpec) -> Result<Tests> {
    let mut out = Tests::new(
        &["g_tau", "g_alpha", "p_tau", "p_alpha"],
        &["alpha", "std_error", "alpha_one", "t", "scaled_alpha"],
    );
    let n = units.len() as f64;
    let rows = units[0].y.len() - 1 - s.lags - s.leads;
    let terms = powers(s.regression);
    let mut den = 0.;
    let mut num = 0.;
    let mut variance_sum = 0.;
    for data in units {
        let k = data.x[0].len();
        let mut x = Mat::zeros(rows, terms + k + s.lags + (s.leads + s.lags + 1) * k);
        let mut lag = Vec::with_capacity(rows);
        let mut y = Vec::with_capacity(rows);
        let changes = data.difference();
        for i in 0..rows {
            let t = s.lags + i;
            y.push(changes[(t, 0)]);
            lag.push(data.y[t]);
            let regressors = deterministic(t + 1, terms)
                .chain(data.x[t].iter().copied())
                .chain((1..=s.lags).map(|j| changes[(t - j, 0)]));
            for (j, v) in regressors.enumerate() {
                x[(i, j)] = v;
            }
            for h in 0..=s.lags + s.leads {
                for j in 0..k {
                    x[(i, terms + k + s.lags + h * k + j)] = changes[(i + h, j + 1)]
                }
            }
        }
        let level = partial(&x, &lag)?;
        let diff = partial(&x, &y)?;
        let d = positive(scaled_dot(&level, &level)?)?;
        let a = scaled_dot(&level, &diff)?;
        let alpha = a / d;
        let e: Vec<_> = diff
            .iter()
            .zip(&level)
            .map(|(v, u)| v - alpha * u)
            .collect();
        check_spread(&e, &y, terms > 0)?;
        let df = rows
            .checked_sub(x.ncols() + 1)
            .filter(|v| *v > 0)
            .ok_or_else(|| invalid("insufficient ECM residual degrees of freedom"))?;
        let se = (positive(scaled_dot(&e, &e)?)? / df as f64 / d).sqrt();
        // Estimate the long-run scale of changes net of the fitted
        // distributed lag of regressor changes.
        let short = fit(
            &x,
            &y.iter()
                .zip(&lag)
                .map(|(dy, l)| dy - alpha * l)
                .collect::<Vec<_>>(),
        )?;
        let start = terms + k + s.lags;
        let net: Vec<_> = (0..rows)
            .map(|i| {
                y[i] - (start..x.ncols())
                    .map(|j| x[(i, j)] * short.coefficients()[j])
                    .sum::<f64>()
            })
            .collect();
        let omega = variance(&e, s.bandwidth, s.kernel)?;
        let adjustment = (omega / variance(&net, s.bandwidth, s.kernel)?).sqrt();
        den += d;
        num += a / adjustment;
        variance_sum += omega / (adjustment * adjustment);
        out.units.push(vec![
            alpha,
            se,
            adjustment,
            alpha / se,
            rows as f64 * alpha / adjustment,
        ]);
    }
    let alpha = num / den;
    out.values = vec![
        neumaier_sum(out.units.iter().map(|v| v[3]))? / n,
        neumaier_sum(out.units.iter().map(|v| v[4]))? / n,
        alpha / (variance_sum / (n * den)).sqrt(),
        rows as f64 * alpha,
    ];
    out.check()
}

pub(super) fn johansen_unit(data: &CointData, s: &PanelCointSpec) -> Result<Vec<f64>> {
    let z = data.levels();
    let fit = crate::johansen(
        z.transpose().as_slice(),
        &JohansenSpec {
            names: (0..z.ncols()).map(|j| format!("series{j}")).collect(),
            regression: s.regression,
            lags: s.lags + 1,
        },
    )?;
    Ok(vec![fit.tests[0].trace, fit.tests[0].max_eigen])
}
