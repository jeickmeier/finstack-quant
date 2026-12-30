//! Select a single differencing operator before any likelihood comparison.
//!
//! Automatic selection checks seasonal roots before ordinary roots. Reusing
//! the decision across orders keeps both the response and date range fixed.
use super::types::{SarimaDifferencing, SarimaSpec};
use crate::{
    AdfRegression, KpssRegression, KpssSpec, KpssTest, RootFit, RootMethod, RootSpec, check_finite,
    check_work, check_workspace, kpss, transform, unit_root,
};
use finstack_quant_core::{Error, Result, math::stats::LeastSquares};

pub(super) struct Decision {
    pub d: usize,
    pub seasonal_d: usize,
    pub seasonal: Option<RootFit>,
    pub ordinary: Vec<KpssTest>,
}

pub(super) fn seasonal_change(values: &[f64], period: usize) -> Result<Vec<f64>> {
    let out: Vec<_> = values
        .iter()
        .skip(period)
        .zip(values)
        .map(|(a, b)| a - b)
        .collect();
    check_finite(&out)?;
    Ok(out)
}

// Regress known level effects out before choosing the operator. All
// coefficients are re-estimated in the final regression with ARIMA errors.
fn adjusted(s: &SarimaSpec) -> Result<Vec<f64>> {
    let Some(first) = s.x.first() else {
        return Ok(s.y.clone());
    };
    let width = first.len();
    let n = s.y.len();
    check_work(
        n.saturating_mul((width + 1).saturating_pow(2)),
        "SARIMA differencing regression",
    )?;
    check_workspace(n.saturating_mul(width + 1).saturating_mul(12))?;
    let design: Vec<_> = s.x.iter().flatten().copied().collect();
    let regression = LeastSquares::fit(&design, width, &s.y, true, None)?;
    Ok(regression.residuals().to_vec())
}

pub(super) fn choose(s: &SarimaSpec, controls: SarimaDifferencing) -> Result<Decision> {
    let limits = s.orders[0];
    if limits.d == 0 && limits.seasonal_d == 0 {
        return Err(Error::Validation(
            "SARIMA automatic differencing needs a positive ordinary or seasonal maximum".into(),
        ));
    }
    let mut values = adjusted(s)?;
    let mut decision = Decision {
        d: 0,
        seasonal_d: 0,
        seasonal: None,
        ordinary: Vec::new(),
    };
    if limits.seasonal_d > 0 {
        let fit = unit_root(&RootSpec {
            y: values.clone(),
            periods: None,
            method: RootMethod::Hegy,
            regression: AdfRegression::Constant,
            lags: 0,
            lag_search: None,
            bandwidth: None,
            season: Some(s.period),
            seasonal_dummies: Some(false),
            breaks: None,
            shift: None,
            trim: None,
            frequency: None,
            max_frequency: None,
            simulations: controls.simulations,
            seed: controls.seed,
            level: 0.05,
        })?;
        let seasonal = fit
            .tests
            .iter()
            .find(|t| t.name == "f_seasonal")
            .ok_or_else(|| {
                Error::Computation("HEGY joint seasonal statistic unavailable".into())
            })?;
        if !seasonal.reject {
            decision.seasonal_d = 1;
            values = seasonal_change(&values, s.period)?;
        }
        decision.seasonal = Some(fit);
    }
    while decision.d < limits.d {
        let test = kpss(
            &values,
            &KpssSpec {
                regression: KpssRegression::Constant,
                bandwidth: controls.bandwidth,
            },
        )?;
        decision.ordinary.push(test);
        if test.statistic <= test.critical_5pct {
            break;
        }
        decision.d += 1;
        if decision.d < limits.d {
            values = transform(&values, 2)?;
        }
    }
    Ok(decision)
}
