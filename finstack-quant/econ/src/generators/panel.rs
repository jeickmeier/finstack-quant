//! Treatment, serial correlation and entity-major panel generators.
//! Panel rows group all dates for one entity together. The date index
//! selects a shared shock, while the entity index selects the unit effect.

use super::{
    GeneratorDesign, Layout, Simulation,
    cross::{index, logit_choice},
    invalid,
};
use crate::{check_finite, check_workspace};
use finstack_quant_core::{
    Result,
    math::{special_functions::logistic, summation::neumaier_sum},
};

pub(super) fn layout(s: &GeneratorDesign, rows: usize) -> Result<Layout> {
    use GeneratorDesign::*;
    let (width, labels) = match s {
        Propensity {
            assignment,
            outcome,
            effect,
        } => {
            let n = assignment.len();
            if n < 2 || n != outcome.len() {
                return Err(invalid(
                    "propensity and outcome intercepts and slopes must align",
                ));
            }
            check_finite(assignment.iter().chain(outcome).chain([effect]))?;
            check_workspace(n.saturating_mul(16))?;
            let mut names = vec!["y".into(), "treated".into()];
            names.extend((1..n).map(|j| format!("x{j}")));
            return Ok(Layout {
                innovations: n + 1,
                names,
            });
        }
        Hac { rho } => {
            if !rho.is_finite() || rho.abs() >= 1. {
                return Err(invalid("HAC serial correlation must be stationary"));
            }
            (1, vec!["error"])
        }
        Panel {
            periods,
            beta,
            mundlak,
            persistence,
            serial,
            common_std,
        } => {
            check_finite(
                beta.iter()
                    .chain([mundlak, persistence, serial, common_std]),
            )?;
            if *periods == 0
                || !rows.is_multiple_of(*periods)
                || *common_std < 0.
                || serial.abs() >= 1.
            {
                return Err(invalid(
                    "panel must be balanced with nonnegative shock scale and stationary disturbance",
                ));
            }
            (4, vec!["entity", "date", "x", "y"])
        }
        Staggered {
            cohorts,
            effects,
            pretrend,
            slope,
        } => {
            check_finite(effects.iter().flatten().chain([pretrend, slope]))?;
            if cohorts.is_empty()
                || !rows.is_multiple_of(cohorts.len())
                || effects.len() != cohorts.len()
            {
                return Err(invalid(
                    "one adoption date and effect path per entity required",
                ));
            }
            let t = rows / cohorts.len();
            if cohorts
                .iter()
                .zip(effects)
                .any(|(&g, path)| g > t || path.len() != if g == 0 { 0 } else { t - g + 1 })
            {
                return Err(invalid(
                    "effect paths must cover adoption through the last date",
                ));
            }
            (4, vec!["entity", "date", "cohort", "x", "treated", "y"])
        }
        _ => return Err(invalid("expected a panel or treatment design")),
    };
    Ok(Layout {
        innovations: width,
        names: labels.into_iter().map(String::from).collect(),
    })
}

pub(super) fn simulate(s: &GeneratorDesign, z: &[Vec<f64>]) -> Result<Simulation> {
    use GeneratorDesign::*;
    let mut out = Simulation::default();
    match s {
        Propensity {
            assignment,
            outcome,
            effect,
        } => {
            let p = assignment.len() - 1;
            for row in z {
                let x = &row[..p];
                let score = index(assignment, x)?;
                let ps = logistic(score)?;
                let treatment = logit_choice(score, row[p])?;
                let untreated = index(outcome, x)? + row[p + 1];
                let mut values = vec![untreated + treatment * effect, treatment];
                values.extend_from_slice(x);
                out.values.push(values);
                out.push("propensity", ps);
                out.push("untreated", untreated);
                out.push("treated", untreated + effect);
            }
            out.push("att", *effect);
        }
        Hac { rho } => {
            let mut error = 0.;
            for draw in z {
                error = rho * error + draw[0];
                out.values.push(vec![error]);
            }
            out.push("long_run_variance", 1. / ((1. - rho) * (1. - rho)));
            out.push("stationary_variance", 1. / (1. - rho * rho));
        }
        Panel {
            periods,
            beta,
            mundlak,
            persistence,
            serial,
            common_std,
        } => {
            for (i, unit) in z.chunks_exact(*periods).enumerate() {
                let mean = neumaier_sum(unit.iter().map(|r| r[0]))? / *periods as f64;
                let alpha = unit[0][1] + mundlak * mean;
                out.push("unit_effect", alpha);
                let (mut y, mut error) = (0., 0.);
                for (t, row) in unit.iter().enumerate() {
                    error = serial * error + row[3];
                    y = beta[0]
                        + beta[1] * row[0]
                        + alpha
                        + persistence * y
                        + common_std * z[t][2]
                        + error;
                    out.push("error", error);
                    out.values.push(vec![i as f64, (t + 1) as f64, row[0], y]);
                }
            }
            out.truth.insert("beta".into(), beta.to_vec());
        }
        Staggered {
            cohorts,
            effects,
            pretrend,
            slope,
        } => {
            let periods = z.len() / cohorts.len();
            let mut by_event = vec![0.; periods];
            let mut counts = vec![0.; periods];
            let mut cohort_sum = vec![0.; periods];
            let mut cohort_n = vec![0.; periods];
            for (i, unit) in z.chunks_exact(periods).enumerate() {
                let g = cohorts[i];
                for (t, row) in unit.iter().enumerate() {
                    let date = t + 1;
                    let treated = g > 0 && date >= g;
                    let trend = if date < g {
                        pretrend * (date as f64 - g as f64)
                    } else {
                        0.
                    };
                    let y0 = unit[0][1] + z[t][2] + slope * row[0] + trend + row[3];
                    let effect = if treated {
                        let e = date - g;
                        let tau = effects[i][e];
                        by_event[e] += tau;
                        counts[e] += 1.;
                        cohort_sum[g - 1] += tau;
                        cohort_n[g - 1] += 1.;
                        tau
                    } else {
                        0.
                    };
                    out.push("untreated", y0);
                    out.push("effect", effect);
                    out.values.push(vec![
                        i as f64,
                        date as f64,
                        g as f64,
                        row[0],
                        f64::from(treated),
                        y0 + effect,
                    ]);
                }
            }
            let n = counts.iter().sum::<f64>();
            if n > 0. {
                out.push("att", by_event.iter().sum::<f64>() / n);
            }
            for (j, &count) in counts.iter().enumerate() {
                if count > 0. {
                    out.push("att_by_event", by_event[j] / count);
                }
                if cohort_n[j] > 0. {
                    out.push("cohort", (j + 1) as f64);
                    out.push("att_by_cohort", cohort_sum[j] / cohort_n[j]);
                }
            }
        }
        _ => return Err(invalid("expected a panel or treatment design")),
    }
    Ok(out)
}
