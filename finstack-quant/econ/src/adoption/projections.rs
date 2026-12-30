//! Contrasts on origin-specific clean risk sets. Saturating the local regression
//! in calendar time permits date-specific slopes and explicit ATT weights.
//!
//! An origin denotes a common calendar period across units. Preserve switchers before controls when joining
//! scores and propensity weights. A small cell can support the contrast
//! while ruling out inference for the aggregated horizon.

use super::adjustment::{Entry, adjusted};
use super::estimation::*;

struct Window {
    t: usize,
    end: usize,
    base: usize,
    start: usize,
    stop: usize,
    exit: bool,
}

impl Window {
    fn new(s: &AdoptionSpec, t: usize, h: i32, periods: usize, exit: bool) -> Option<Self> {
        let end = t.checked_add_signed(h as isize)?;
        let base = if h < 0 && s.varying_base {
            end.checked_sub(1)?
        } else {
            t - 1
        };
        let mut start = base.min(end);
        let mut stop = t.max(end);
        if let Some(lp) = &s.projection {
            let needed = lp
                .stabilization
                .max(lp.baseline)
                .max(lp.outcome_lags)
                .max(lp.difference_lags + 1);
            start = start.min(t.checked_sub(needed)?);
            if lp.balanced {
                start = start.min(t.checked_add_signed(s.horizons[0] as isize)?);
                stop = stop.max(t.checked_add_signed(s.horizons[s.horizons.len() - 1] as isize)?);
            }
        }
        (stop < periods).then_some(Self {
            t,
            end,
            base,
            start,
            stop,
            exit,
        })
    }

    fn eligible(&self, p: &Panel, s: &AdoptionSpec, u: usize, switch: bool) -> bool {
        let Self {
            t,
            start,
            stop,
            exit,
            ..
        } = *self;
        if let Some(lp) = &s.projection {
            return (start..t).all(|i| !p.exposed(u, i))
                && if switch {
                    (!lp.first_only || p.first[u] == Some(t))
                        && (lp.rule != ExposureRule::OneOff
                            || (t + 1..=stop).all(|i| !p.exposed(u, i)))
                } else {
                    (t..=stop).all(|i| !p.exposed(u, i))
                };
        }
        if s.method == AdoptionMethod::Switching {
            return (start..t).all(|i| p.exposed(u, i) == exit)
                && (t..=stop).all(|i| p.exposed(u, i) == (switch != exit));
        }
        if switch {
            p.first[u] == Some(t)
        } else {
            p.first[u].is_none_or(|g| s.not_yet && g > self.end.max(self.base))
        }
    }

    fn estimate(
        &self,
        p: &Panel,
        s: &AdoptionSpec,
        units: &[usize],
        n: usize,
        k: usize,
        cell: &mut AdoptionCell,
    ) -> Result<Estimate> {
        let mut x = Vec::new();
        let mut y = Vec::new();
        let mut weights = Vec::new();
        let t = self.t;
        let entry = if let Some(lp) = &s.projection {
            if let Some(rows) = &lp.entry_covariates {
                let entry = Entry::estimate(rows, p, units, t, n)?;
                cell.propensity = Some(entry.probabilities.clone());
                Some(entry)
            } else {
                cell.propensity = lp
                    .propensity
                    .as_ref()
                    .map(|p0| units.iter().map(|&u| p0[p.row(u, t)]).collect());
                None
            }
        } else {
            None
        };
        let sign = if self.exit { -1. } else { 1. };
        for (j, &u) in units.iter().enumerate() {
            let base = if let Some(lp) = &s.projection {
                neumaier_sum((t - lp.baseline..t).map(|i| p.outcome(u, i) / lp.baseline as f64))?
            } else {
                p.outcome(u, self.base)
            };
            let w = if let Some(probs) = &cell.propensity
                && j >= n
            {
                let prob = probs[j];
                prob / (1. - prob)
            } else {
                1.
            };
            y.push(finite(sign * (p.outcome(u, self.end) - base))?);
            weights.push(w);
            if s.projection.is_some() {
                x.push(f64::from(j < n));
            }
            if let Some(c) = &s.covariates {
                let date = if s.projection.is_some() {
                    t - 1
                } else {
                    self.base.min(self.end)
                };
                x.extend_from_slice(&c[p.row(u, date)]);
            }
            if let Some(lp) = &s.projection {
                for lag in 1..=lp.outcome_lags {
                    x.push(p.outcome(u, t - lag));
                }
                for lag in 1..=lp.difference_lags {
                    x.push(finite(p.outcome(u, t - lag) - p.outcome(u, t - lag - 1))?);
                }
            }
        }
        let mut score = vec![0.; p.units()];
        let value = if k == 0 {
            let mut contrast = 0.;
            for (range, direction) in [(0..n, 1.), (n..y.len(), -1.)] {
                let sum = neumaier_sum(range.clone().map(|i| weights[i]))?;
                let mean = neumaier_sum(range.clone().map(|i| weights[i] / sum * y[i]))?;
                for i in range {
                    score[units[i]] = finite(direction * weights[i] / sum * (y[i] - mean))?;
                }
                contrast += direction * mean;
            }
            finite(contrast)?
        } else if s.method == AdoptionMethod::GroupTime {
            adjusted(&x, &y, units, n, k, &mut score)?
        } else {
            let model = fit(&x, &y, k + 1, true, Some(&weights))?;
            for ((&u, &e), w) in units
                .iter()
                .zip(model.residuals())
                .zip(model.coefficient_weight_column(1)?)
            {
                score[u] = finite(e * w)?;
            }
            model.coefficients()[1]
        };
        if let Some(entry) = entry {
            entry.adjust(&mut score, units, n)?;
        }
        Ok(Estimate {
            value,
            score,
            switches: n,
            clusters: units.len(),
            inference: n >= 2 && units.len() - n >= 2,
        })
    }
}

fn aggregate(p: &Panel, parts: Vec<(Estimate, Vec<usize>)>) -> Result<Option<Estimate>> {
    let switches = parts.iter().map(|(e, _)| e.switches).sum::<usize>();
    if switches == 0 {
        return Ok(None);
    }
    let value = neumaier_sum(
        parts
            .iter()
            .map(|(e, _)| e.value * (e.switches as f64 / switches as f64)),
    )?;
    let mut score = vec![0.; p.units()];
    let mut contributors = BTreeSet::new();
    let mut inference = true;
    for (e, units) in parts {
        inference &= e.inference;
        contributors.extend(units.iter().copied());
        for &u in &units {
            score[u] += e.score[u] * (e.switches as f64 / switches as f64);
        }
        // Empirical cohort shares also vary when entire units are resampled.
        for &u in &units[..e.switches] {
            score[u] += (e.value - value) / switches as f64;
        }
    }
    check_finite(&score)?;
    Ok(Some(Estimate {
        value,
        score,
        switches,
        clusters: contributors.len(),
        inference,
    }))
}

pub(super) fn contrasts(
    p: &Panel,
    s: &AdoptionSpec,
    mut k: usize,
    cells: &mut Vec<AdoptionCell>,
) -> Result<Vec<Option<Estimate>>> {
    let periods = p.dates.len();
    if let Some(lp) = &s.projection {
        if lp.stabilization == 0
            || lp.baseline == 0
            || [
                lp.stabilization,
                lp.baseline,
                lp.outcome_lags,
                lp.difference_lags,
            ]
            .into_iter()
            .any(|l| l >= periods)
        {
            return Err(invalid("infeasible stabilization, baseline or lag length"));
        }
        if let Some(probs) = &lp.propensity
            && (probs.len() != p.y.len() || probs.iter().any(|&x| !(x > 0. && x < 1.)))
        {
            return Err(invalid(
                "propensity overlap requires a probability strictly in (0,1) for every row",
            ));
        }
        if lp.propensity.is_some() && lp.entry_covariates.is_some() {
            return Err(invalid("choose either supplied or estimated propensity"));
        }
        let q = width(&lp.entry_covariates, p.y.len())?;
        if q > 0 {
            p.budget(q + 1, s.horizons.len().saturating_mul(100))?;
        }
        k += lp.outcome_lags + lp.difference_lags;
    }
    let switches = s.method == AdoptionMethod::Switching;
    let dirs: &[bool] = if switches { &[false, true] } else { &[false] };
    p.budget(k + 2, s.horizons.len() * dirs.len())?;
    if switches || s.projection.is_some() {
        check_work(
            p.y.len()
                .saturating_mul(periods)
                .saturating_mul(s.horizons.len())
                .saturating_mul(dirs.len()),
            "clean control histories",
        )?;
    }
    let mut path = vec![];
    for &h in &s.horizons {
        let mut parts = vec![];
        for t in 1..periods {
            for &exit in dirs {
                let changed = |u| p.exposed(u, t - 1) == exit && p.exposed(u, t) != exit;
                if !(0..p.units()).any(changed) {
                    continue;
                }
                let mut cell = AdoptionCell {
                    origin: p.dates[t],
                    horizon: h,
                    exit,
                    switch_rows: vec![],
                    control_rows: vec![],
                    clean_start: None,
                    clean_end: None,
                    propensity: None,
                    effect: None,
                    unavailable: None,
                };
                if let Some(w) = Window::new(s, t, h, periods, exit) {
                    if s.projection.is_some() {
                        cell.clean_start = Some(p.dates[w.start]);
                        cell.clean_end = Some(p.dates[w.stop]);
                    }
                    let mut units: Vec<_> = (0..p.units())
                        .filter(|&u| changed(u) && w.eligible(p, s, u, true))
                        .collect();
                    let n = units.len();
                    cell.switch_rows = units.iter().map(|&u| p.row(u, t)).collect();
                    units.extend(
                        (0..p.units()).filter(|&u| !changed(u) && w.eligible(p, s, u, false)),
                    );
                    cell.control_rows = units[n..].iter().map(|&u| p.row(u, t)).collect();
                    if n == 0 {
                        cell.unavailable = Some("no eligible transitions".into());
                    } else if n == units.len() {
                        cell.unavailable = Some("no clean controls".into());
                    } else {
                        let e = w.estimate(p, s, &units, n, k, &mut cell)?;
                        cell.effect = Some(e.value);
                        parts.push((e, units));
                    }
                } else {
                    cell.unavailable = Some("outside calendar support".into());
                }
                cells.push(cell);
            }
        }
        path.push(aggregate(p, parts)?);
    }
    Ok(path)
}
