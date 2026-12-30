//! Regression with SARIMA errors and model-based series extension.
//! A vintage selects its own transformation and intervention set. The revision
//! comparison repeats that procedure after withholding the final year.

use super::{
    calendar::{self, Design},
    seasonal_reconstruction, seats,
    types::*,
    x11,
};
use crate::{SarimaFit, SarimaFixed, SarimaOrder, SarimaSpec, sarima};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{exp, log},
        summation::neumaier_sum,
    },
};

fn estimate(spec: &SeasonalSpec, pad: usize, design: &Design, y: &[f64]) -> Result<SarimaFit> {
    let n = y.len();
    let orders = if spec.orders.is_empty() {
        [(1, 1), (0, 1), (1, 0), (0, 0)]
            .map(|(q, seasonal_q)| SarimaOrder {
                p: 0,
                d: 1,
                q,
                seasonal_p: 0,
                seasonal_d: 1,
                seasonal_q,
            })
            .to_vec()
    } else {
        spec.orders.clone()
    };
    let (x, future_x) = if design.names.is_empty() {
        (vec![], vec![])
    } else {
        (
            design.rows[pad..pad + n].to_vec(),
            design.rows[pad + n..].to_vec(),
        )
    };
    sarima(&SarimaSpec {
        y: y.to_vec(),
        x,
        future_x,
        orders,
        period: spec.period,
        method: spec.estimation,
        term: spec.term,
        search: spec.search,
        criterion: spec.criterion,
        horizon: pad,
        level: 0.95,
        fixed: spec.fixed.clone(),
        differencing: spec.differencing,
    })
}

struct Regression {
    transform: SeasonalTransform,
    choices: Vec<SeasonalChoice>,
    model: SarimaFit,
    y: Vec<f64>,
    design: Design,
    events: Vec<SeasonalIntervention>,
}

fn candidate(
    spec: &SeasonalSpec,
    pad: usize,
    design: &Design,
    transform: SeasonalTransform,
) -> Result<(f64, Vec<f64>, SarimaFit)> {
    let logged = transform == SeasonalTransform::Log;
    if logged && spec.y.iter().any(|&x| x <= 0.) {
        return Err(Error::Validation(
            "log adjustment requires strictly positive observations".into(),
        ));
    }
    let y = if logged {
        spec.y.iter().copied().map(log).collect()
    } else {
        spec.y.clone()
    };
    let model = estimate(spec, pad, design, &y)?;
    // Differencing may select different integration orders for the two
    // transformations. Compare predictive densities on identical rows by
    // conditioning on the maximum permitted initial observations.
    let (start, likelihood) =
        if spec.transform == SeasonalTransform::Auto && spec.differencing.is_some() {
            let first = spec.orders.first();
            let lost = first.map_or(spec.period + 1, |o| o.d + o.seasonal_d * spec.period);
            let start = lost + model.start - model.order.d - model.order.seasonal_d * spec.period;
            if start >= y.len() {
                return Err(Error::Validation(
                    "seasonal transform selection requires a nonempty common sample".into(),
                ));
            }
            let score = neumaier_sum(
                model
                    .innovations
                    .iter()
                    .zip(&model.innovation_variance)
                    .skip(start - model.start)
                    .map(|(e, v)| -0.5 * (log(std::f64::consts::TAU) + log(*v) + e * e / v)),
            )?;
            (start, score)
        } else {
            (model.start, model.log_likelihood)
        };
    let jacobian = if logged {
        neumaier_sum(y[start..].iter().copied())?
    } else {
        0.
    };
    let score =
        crate::ensure_finite_computation(likelihood - jacobian, "nonfinite adjusted likelihood")?;
    Ok((score, y, model))
}

fn regress(spec: &SeasonalSpec, pad: usize) -> Result<Regression> {
    let mut events = spec.interventions.clone();
    let mut design = calendar::build(spec, pad, &events)?;
    let mut choices = vec![];
    let options = if spec.transform == SeasonalTransform::Auto {
        &[SeasonalTransform::Additive, SeasonalTransform::Log][..]
    } else {
        std::slice::from_ref(&spec.transform)
    };
    let mut winner = None;
    let mut best = f64::NEG_INFINITY;
    let mut failure = None;
    for &transform in options {
        match candidate(spec, pad, &design, transform) {
            Ok((score, y, model)) => {
                choices.push(SeasonalChoice {
                    transform,
                    order: Some(model.order),
                    log_likelihood: Some(score),
                    diagnostic: None,
                });
                if score > best {
                    best = score;
                    winner = Some((transform, y, model));
                }
            }
            Err(e) => {
                choices.push(SeasonalChoice {
                    transform,
                    order: None,
                    log_likelihood: None,
                    diagnostic: Some(e.to_string()),
                });
                if failure.is_none() {
                    failure = Some(e);
                }
            }
        }
    }
    let (transform, y, mut model) = winner.ok_or_else(|| {
        failure.unwrap_or_else(|| Error::Computation("no eligible transformation".into()))
    })?;
    if let Some(d) = spec.detect {
        for _ in 0..d.limit {
            let Some(event) = detect(spec, &events, &model, d)? else {
                break;
            };
            events.push(event);
            design = calendar::build(spec, pad, &events)?;
            model = estimate(spec, pad, &design, &y)?;
        }
    }
    Ok(Regression {
        transform,
        choices,
        model,
        y,
        design,
        events,
    })
}

// Conditional intervention scores use A(B) h(B) / M(B) as the response
// of one-step shocks to a unit intervention h on transformed levels. Screen
// only scored dates to avoid unidentifiable changes in diffuse initial levels.
fn detect(
    spec: &SeasonalSpec,
    events: &[SeasonalIntervention],
    model: &SarimaFit,
    d: SeasonalDetection,
) -> Result<Option<SeasonalIntervention>> {
    let n = model.innovations.len();
    let mut ar = vec![1.];
    ar.extend(model.expanded_ar.iter().map(|a| -a));
    for _ in 0..model.order.d {
        ar = seats::convolve(&ar, &[1., -1.]);
    }
    if model.order.seasonal_d == 1 {
        let mut diff = vec![0.; spec.period + 1];
        diff[0] = 1.;
        diff[spec.period] = -1.;
        ar = seats::convolve(&ar, &diff);
    }
    let mut best = d.threshold;
    let mut selected = None;
    for kind in [
        SeasonalKind::AdditiveOutlier,
        SeasonalKind::LevelShift,
        SeasonalKind::TemporaryChange,
    ] {
        let pulse: Vec<_> = (0..n)
            .map(|t| calendar::profile(kind, d.decay, t))
            .collect();
        let mut response = seats::convolve(&ar, &pulse);
        for t in 0..n {
            let prev = neumaier_sum(
                response[..t]
                    .iter()
                    .rev()
                    .zip(&model.expanded_ma)
                    .map(|(x, m)| x * m),
            )?;
            response[t] -= prev;
        }
        for t in 0..n {
            let index = model.start + t;
            if (kind != SeasonalKind::AdditiveOutlier && t + 1 == n)
                || (kind == SeasonalKind::LevelShift && index == 0)
            {
                continue;
            }
            let (year, period) = calendar::time(spec, index as i32);
            if events.iter().any(|e| (e.year, e.period) == (year, period)) {
                continue;
            }
            let mut num = 0.;
            let mut den = 0.;
            for (i, &v) in response[..n - t].iter().enumerate() {
                let weight = v / model.innovation_variance[t + i];
                num += weight * model.innovations[t + i];
                den += weight * v;
            }
            let score = crate::ensure_finite_computation(
                num.abs() / den.sqrt(),
                "nonfinite intervention score",
            )?;
            if score > best {
                best = score;
                selected = Some(SeasonalIntervention {
                    year,
                    period,
                    kind,
                    decay: (kind == SeasonalKind::TemporaryChange).then_some(d.decay),
                });
            }
        }
    }
    Ok(selected)
}

fn reverse(spec: &SeasonalSpec, y: &[f64], model: &SarimaFit, pad: usize) -> Result<Vec<f64>> {
    let sign = if (model.order.d + model.order.seasonal_d).is_multiple_of(2) {
        1.
    } else {
        -1.
    };
    let fixed = SarimaFixed {
        ar: model.ar.clone(),
        ma: model.ma.clone(),
        seasonal_ar: model.seasonal_ar.clone(),
        seasonal_ma: model.seasonal_ma.clone(),
        regression: vec![],
        constant: sign * model.constant,
        variance: model.variance,
    };
    let mut back = sarima(&SarimaSpec {
        y: y.iter().rev().copied().collect(),
        x: vec![],
        future_x: vec![],
        orders: vec![model.order],
        period: spec.period,
        method: spec.estimation,
        term: spec.term,
        search: spec.search,
        criterion: spec.criterion,
        horizon: pad,
        level: 0.95,
        fixed: Some(fixed),
        differencing: None,
    })?
    .forecasts;
    back.reverse();
    Ok(back)
}

#[derive(Default)]
struct Effects {
    calendar: f64,
    shift: f64,
    pulse: f64,
}
impl Effects {
    fn total(&self) -> f64 {
        self.calendar + self.shift + self.pulse
    }
}
fn effects(regression: &Regression) -> Vec<Effects> {
    let c = regression.design.calendar;
    regression
        .design
        .rows
        .iter()
        .map(|row| {
            let mut e = Effects::default();
            for (j, (&x, &b)) in row.iter().zip(&regression.model.regression).enumerate() {
                if j < c {
                    e.calendar += x * b;
                } else if regression.events[j - c].kind == SeasonalKind::LevelShift {
                    e.shift += x * b;
                } else {
                    e.pulse += x * b;
                }
            }
            e
        })
        .collect()
}

fn original(x: f64, transform: SeasonalTransform) -> f64 {
    if transform == SeasonalTransform::Log {
        exp(x)
    } else {
        x
    }
}

fn decompose(
    spec: &SeasonalSpec,
    reg: &Regression,
    series: &[f64],
    e: &[Effects],
    pad: usize,
    controls: X11Spec,
) -> Result<(SeasonalComponents, Option<X11Diagnostics>)> {
    let n = spec.y.len();
    let mut diagnostics = None;
    let (mut trend, mut seasonal, mut irregular) = match spec.method {
        SeasonalMethod::X11 => {
            let result = x11::extract(
                series,
                spec.period,
                n,
                controls,
                reg.transform == SeasonalTransform::Log,
            )?;
            diagnostics = Some(result.diagnostics);
            (result.trend, result.seasonal, result.irregular)
        }
        SeasonalMethod::Seats => seats::extract(&series[pad..pad + n], &reg.model, spec.term)?,
    };
    let mut calendar = vec![];
    for (i, v) in e[pad..pad + n].iter().enumerate() {
        trend[i] = original(trend[i] + v.shift, reg.transform);
        irregular[i] = original(irregular[i] + v.pulse, reg.transform);
        seasonal[i] = original(seasonal[i], reg.transform);
        calendar.push(original(v.calendar, reg.transform));
    }
    let scale = if reg.transform == SeasonalTransform::Log {
        SeasonalScale::Multiplicative
    } else {
        SeasonalScale::Additive
    };
    let components = seasonal_reconstruction(&SeasonalReconstructionSpec {
        scale,
        trend,
        seasonal,
        irregular,
        calendar: Some(calendar),
    })?;
    Ok((components, diagnostics))
}

fn vintage(spec: &SeasonalSpec) -> Result<SeasonalFit> {
    let n = spec.y.len();
    let pad = if spec.method == SeasonalMethod::X11 && !spec.x11.is_some_and(|x| x.asymmetric) {
        let years = if spec.x11.is_some() { 12 } else { 8 };
        spec.horizon.max(spec.period.saturating_mul(years))
    } else {
        spec.horizon
    };
    calendar::validate(spec, pad)?;
    let controls = x11::controls(spec)?;
    let reg = regress(spec, pad)?;
    let e = effects(&reg);
    let preadjusted: Vec<_> = reg
        .y
        .iter()
        .zip(&e[pad..])
        .map(|(v, x)| v - x.total())
        .collect();
    let mut series = reverse(spec, &preadjusted, &reg.model, pad)?;
    let backcasts: Vec<_> = (pad - spec.horizon..pad)
        .map(|i| original(series[i] + e[i].total(), reg.transform))
        .collect();
    let forecasts: Vec<_> = reg.model.forecasts[..spec.horizon]
        .iter()
        .map(|&v| original(v, reg.transform))
        .collect();
    if forecasts
        .iter()
        .chain(&backcasts)
        .any(|x| !x.is_finite() || (reg.transform == SeasonalTransform::Log && *x <= 0.))
    {
        return Err(Error::Computation(
            "seasonal prediction overflow or underflow".into(),
        ));
    }
    series.extend(&preadjusted);
    series.extend(
        reg.model
            .forecasts
            .iter()
            .zip(&e[pad + n..])
            .map(|(v, x)| v - x.total()),
    );
    let (components, diagnostic, x11) = match decompose(spec, &reg, &series, &e, pad, controls) {
        Ok((c, x11)) => (Some(c), None, x11),
        Err(err) => (None, Some(err.to_string()), None),
    };
    Ok(SeasonalFit {
        n_obs: n,
        period: spec.period,
        start_year: spec.start_year,
        start_period: spec.start_period,
        requested: spec.method,
        method: components.as_ref().map(|_| spec.method),
        transform: reg.transform,
        choices: reg.choices,
        model: reg.model,
        regressors: reg.design.names,
        interventions: reg.events,
        preadjusted,
        forecasts,
        backcasts,
        components,
        x11,
        diagnostic,
        revision: None,
    })
}

fn revision(spec: &SeasonalSpec, latest: &SeasonalComponents) -> Result<SeasonalRevision> {
    let mut prior = spec.clone();
    let end = spec.y.len() - spec.period;
    let start = end - spec.period;
    let cutoff = calendar::time(spec, end as i32);
    prior.y.truncate(end);
    prior.revise = false;
    for i in (0..prior.interventions.len()).rev() {
        let e = prior.interventions[i];
        if (e.year, e.period) >= cutoff {
            if let Some(fixed) = &mut prior.fixed {
                fixed
                    .regression
                    .remove(fixed.regression.len() - prior.interventions.len() + i);
            }
            prior.interventions.remove(i);
        }
    }
    let fit = vintage(&prior)?;
    let c = fit
        .components
        .ok_or_else(|| Error::Computation(fit.diagnostic.unwrap_or_default()))?;
    let previous = c.adjusted[start..end].to_vec();
    let difference: Vec<_> = latest.adjusted[start..end]
        .iter()
        .zip(&previous)
        .map(|(a, b)| a - b)
        .collect();
    crate::check_finite(&difference)?;
    Ok(SeasonalRevision {
        start,
        transform: fit.transform,
        order: fit.model.order,
        previous,
        difference,
    })
}

/// Adjust calendar effects and seasonality by regression with SARIMA errors.
/// X-11 uses fixed or automatically selected seasonal and Henderson filters
/// with model-based or asymmetric endpoints. Log-additive X-11 corrects the
/// back-transformed trend for bias and offsets the irregular component to
/// preserve the adjusted series. SEATS uses canonical finite-sample
/// signal extraction for admissible seasonal models.
///
/// # Arguments
///
/// * `spec` - In [`crate::SeasonalSpec`], date the first flow by Gregorian year and
///   one-based month or quarter. Supply at least four consecutive years, or five to
///   measure revisions. Choose X-11 or SEATS and a positive horizon in periods.
///   Explicit logs require positive flows. An empty order list compares four airline
///   submodels. Fixed coefficients require one explicit order and transformation
///   with detection disabled.
///
/// # Returns
///
/// A [`crate::SeasonalFit`] with the selected regression, original-scale
/// extensions and, when extraction succeeds, one component row per input
/// date. A failed extraction leaves `components` and `method` absent.
/// A failed revision comparison retains the current components. Inspect
/// `diagnostic` in both cases. With log transforms the extensions are medians.
///
/// # Errors
///
/// Rejects invalid specifications, nonfinite data, unidentified regressions,
/// exhausted model searches and invalid predictions. After a successful fit
/// an extraction failure is reported in the returned diagnostic.
///
/// # References
///
/// - U.S. Census Bureau (2017),
///   [X-13ARIMA-SEATS Reference Manual](https://www.census.gov/library/working-papers/2017/adrm/docx13ashtml.html).
///   This implementation supports selected X-11 and SEATS procedures with
///   its own model selection and diagnostics.
pub fn seasonal_adjustment(spec: &SeasonalSpec) -> Result<SeasonalFit> {
    let mut fit = vintage(spec)?;
    if let Some(c) = &fit.components
        && spec.revise
    {
        match revision(spec, c) {
            Ok(v) => fit.revision = Some(v),
            Err(err) => fit.diagnostic = Some(format!("revision analysis failed: {err}")),
        }
    }
    Ok(fit)
}
