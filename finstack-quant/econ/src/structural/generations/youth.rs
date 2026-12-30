//! Local continuous-time equilibrium under constant mortality. Capital is
//! predetermined. Consumption jumps to the stable direction of the selected stationary
//! root.

use super::cohorts::{CohortFit, bracket, controls, failed, invalid};
use crate::{check_finite, check_work, check_workspace};
use finstack_quant_core::Result;
use finstack_quant_core::math::elementary::{exp, pow};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Log-utility perpetual youth, unit aggregate labor and Cobb-Douglas output.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct YouthSpec {
    /// Positive continuous discount rate per unit of elapsed time.
    pub discount: f64,
    /// Nonnegative constant death hazard paid to survivors as an annuity premium.
    pub mortality: f64,
    /// Positive flow output at unit capital and unit aggregate labor.
    pub productivity: f64,
    /// Capital income fraction strictly between zero and one.
    pub capital_share: f64,
    /// Nonnegative instantaneous physical depreciation rate.
    pub depreciation: f64,
    /// Nonnegative real public debt per capita, rolled at the riskless rate.
    pub debt: f64,
    /// Nonnegative government consumption per unit time, financed by lump-sum taxes.
    pub spending: f64,
    /// Ordered disjoint positive capital brackets with positive available
    /// consumption, one sign change or exact endpoint per candidate.
    pub brackets: Vec<[f64; 2]>,
    /// Zero-based bracket to use. Required when more than one is provided.
    pub root: Option<usize>,
    /// Positive predetermined capital at time zero.
    pub initial_capital: f64,
    /// Nonempty, strictly increasing nonnegative observation times in the time unit
    /// used by the mortality and discount rates.
    pub times: Vec<f64>,
    /// Target instantaneous log inflation rate.
    pub inflation_target: f64,
    /// Active Taylor response to inflation deviations, strictly above one.
    pub feedback: f64,
    /// One additive nominal rate shift per observation time in the same units as the
    /// inflation target. Use zero at dates without intervention.
    pub policy: Vec<f64>,
    /// Absolute stationary Euler residual bound per unit of consumption in [1e-14, 1e-4].
    pub tolerance: f64,
    /// Positive evaluation limit for each bracket.
    pub max_iterations: usize,
}

/// A perpetual-youth observation in levels or instantaneous rates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct YouthDate {
    /// Elapsed time in the units of the death hazard.
    pub time: f64,
    /// Capital stock per person along the selected local solution.
    pub capital: f64,
    /// Consumption in real goods per person per unit of elapsed time.
    pub consumption: f64,
    /// Real net interest rate before annuitization.
    pub rate: f64,
    /// Return to surviving households inclusive of the mortality credit.
    pub annuity_rate: f64,
    /// Taxes covering government absorption and real debt interest.
    pub taxes: f64,
    /// Inflation consistent with the nominal rule and Fisher relation.
    pub inflation: f64,
    /// Nominal interest rate in continuous time.
    pub nominal_rate: f64,
    /// Exact nonlinear capital drift evaluated at the reported allocation.
    pub capital_drift: f64,
    /// Exact nonlinear consumption drift evaluated at the reported allocation.
    pub consumption_drift: f64,
}

impl YouthSpec {
    fn rate(&self, k: f64) -> f64 {
        self.capital_share * self.productivity * pow(k, self.capital_share - 1.) - self.depreciation
    }
    fn available(&self, k: f64) -> f64 {
        self.productivity * pow(k, self.capital_share) - self.depreciation * k - self.spending
    }
    fn turnover(&self) -> f64 {
        self.mortality * (self.discount + self.mortality)
    }
    fn growth(&self, k: f64, c: f64) -> f64 {
        (self.rate(k) - self.discount) * c - self.turnover() * (k + self.debt)
    }
    fn euler(&self, k: f64) -> Result<f64> {
        let c = self.available(k);
        if !(c > 0. && c.is_finite()) {
            return Err(invalid(
                "stationary consumption must be positive and finite",
            ));
        }
        // Evaluate Cdot/C directly. A tiny consumption level must not erase
        // a material interest-rate discrepancy or underflow the residual.
        let drag = self.turnover() * (k / c + self.debt / c);
        Ok(self.rate(k) - self.discount - drag)
    }
    fn point(&self, time: f64, k: f64, c: f64, neutral: f64, shift: f64) -> Result<YouthDate> {
        let rate = self.rate(k);
        let inflation = self.inflation_target + (rate - neutral - shift) / (self.feedback - 1.);
        let point = YouthDate {
            time,
            capital: k,
            consumption: c,
            rate,
            annuity_rate: rate + self.mortality,
            taxes: self.spending + rate * self.debt,
            inflation,
            nominal_rate: rate + inflation,
            capital_drift: self.available(k) - c,
            consumption_drift: self.growth(k, c),
        };
        check_finite(&[
            k,
            c,
            rate,
            point.annuity_rate,
            point.taxes,
            inflation,
            point.nominal_rate,
            point.capital_drift,
            point.consumption_drift,
        ])?;
        if k <= 0. || c <= 0. {
            return Err(failed("infeasible perpetual-youth allocation"));
        }
        Ok(point)
    }
}

pub(super) fn solve(s: &YouthSpec) -> Result<CohortFit> {
    controls(s.tolerance, s.max_iterations)?;
    check_workspace(
        s.times
            .len()
            .saturating_mul(192)
            .saturating_add(s.brackets.len().saturating_mul(20)),
    )?;
    check_work(
        s.max_iterations
            .saturating_mul(s.brackets.len())
            .saturating_add(s.times.len()),
        "perpetual-youth saddle path",
    )?;
    check_finite(&[
        s.discount,
        s.mortality,
        s.productivity,
        s.capital_share,
        s.depreciation,
        s.debt,
        s.spending,
        s.initial_capital,
        s.inflation_target,
        s.feedback,
    ])?;
    check_finite(&s.times)?;
    check_finite(&s.policy)?;
    if s.discount <= 0.
        || s.mortality < 0.
        || s.productivity <= 0.
        || s.capital_share <= 0.
        || s.capital_share >= 1.
        || s.depreciation < 0.
        || s.debt < 0.
        || s.spending < 0.
        || s.feedback <= 1.
        || s.initial_capital <= 0.
        || s.times.is_empty()
        || s.times[0] < 0.
        || s.times.windows(2).any(|p| p[0] >= p[1])
        || s.policy.len() != s.times.len()
        || s.brackets.windows(2).any(|p| p[0][1] >= p[1][0])
    {
        return Err(invalid(
            "invalid perpetual-youth calibration, dates or brackets",
        ));
    }
    let selected = s
        .root
        .or_else(|| (s.brackets.len() == 1).then_some(0))
        .filter(|&i| i < s.brackets.len())
        .ok_or_else(|| invalid("select a stationary root"))?;
    let roots = s
        .brackets
        .iter()
        .map(|&bounds| {
            bracket(bounds, s.tolerance, s.max_iterations, |k| {
                Ok((s.euler(k)?, k))
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let k = roots[selected];
    let c = s.available(k);
    let r = s.rate(k);
    let steady = s.point(0., k, c, r, 0.)?;
    // Jacobian of (Kdot, Cdot). The off-diagonal in the first row is -1.
    let lower = (s.capital_share - 1.) * (r + s.depreciation) * c / k - s.turnover();
    let half_trace = r - 0.5 * s.discount;
    let radius = (0.25 * s.discount * s.discount - lower).sqrt();
    let eigenvalues = [half_trace - radius, half_trace + radius];
    check_finite(&eigenvalues)?;
    if eigenvalues[0] >= -s.tolerance || eigenvalues[1] <= s.tolerance {
        return Err(failed(
            "selected perpetual-youth root is not a resolved saddle",
        ));
    }
    let slope = r - eigenvalues[0];
    let path = s
        .times
        .iter()
        .zip(&s.policy)
        .map(|(&time, &shift)| {
            let gap = (s.initial_capital - k) * exp(eigenvalues[0] * time);
            s.point(time, k + gap, c + slope * gap, r, shift)
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(CohortFit::Youth {
        roots,
        selected,
        steady,
        eigenvalues,
        slope,
        path,
    })
}
