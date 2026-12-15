//! Forecasts on a panel frozen at a single information cutoff.
//!
//! The caller selects released training rows and current peer membership,
//! excludes issuer holdouts from estimation, and builds forecast predictors
//! under a common macro path. Static within fits take exogenous columns only.

use crate::{
    Covariance, FeSpec, LinearSpec, PanelIndex, Target, check_names, check_workspace,
    fixed_effects, forecast::projection::Snapshot, linear,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        stats::{mean, median},
        summation::neumaier_sum,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// One complete released issuer-quarter in the estimation window.
#[derive(Clone, Debug)]
pub(crate) struct Row {
    pub entity: String,
    pub period: i32,
    pub sector: String,
    pub x: Vec<f64>,
    pub y: f64,
}

/// Forecast features for an eligible member, including the focal borrower.
#[derive(Clone, Debug)]
pub(crate) struct Subject {
    pub entity: String,
    pub sector: String,
    pub comparable: String,
    pub holdout: bool,
    pub x: Option<Vec<f64>>,
}

/// Leave-one-issuer-out comparison on a common measure and forecast date.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PeerComparison {
    /// Number of eligible peer estimates, excluding the focal borrower.
    pub count: usize,
    /// Included issuer identifiers in lexical order.
    pub peers: Vec<String>,
    /// Reasons for excluding other candidates in the supplied membership snapshot.
    pub excluded: BTreeMap<String, String>,
    /// Median peer estimate in target units, absent without comparable peers.
    pub median: Option<f64>,
    /// Focal estimate minus peer median in target units, absent without peers.
    pub difference: Option<f64>,
    /// One plus the number of strictly better peers. Ties share a rank.
    pub rank: Option<usize>,
    /// True when larger values are preferred, false when smaller values are preferred.
    pub higher_better: bool,
}

/// Common shape for estimation and held-out projection. The first ordered
/// sector supplies the reference intercept and reference slopes.
#[derive(Debug)]
pub(crate) struct Design {
    width: usize,
    sectors: Vec<String>,
    interactions: Vec<usize>,
    within: bool,
}

impl Design {
    pub(crate) fn new(
        sectors: Vec<String>,
        drivers: &[String],
        interactions: &[String],
        within: bool,
    ) -> Result<Self> {
        if (within || sectors.len() < 2) && !interactions.is_empty() {
            return Err(Error::Validation(
                "sector interactions require multiple represented sectors in a population fit"
                    .into(),
            ));
        }
        Ok(Self {
            width: drivers.len(),
            sectors,
            interactions: interactions
                .iter()
                .map(|term| {
                    drivers.iter().position(|name| name == term).ok_or_else(|| {
                        Error::Validation(format!("unsupported panel interaction driver {term:?}"))
                    })
                })
                .collect::<Result<_>>()?,
            within,
        })
    }

    pub(crate) fn terms(&self, drivers: &[String]) -> Vec<String> {
        let mut names = drivers.to_vec();
        for sector in self.sectors.iter().skip(1) {
            names.push(format!("sector[{sector}]"));
            names.extend(
                self.interactions
                    .iter()
                    .map(|&k| format!("sector[{sector}] × {}", drivers[k])),
            );
        }
        names
    }

    pub(crate) fn encode(&self, sector: &str, x: &[f64], out: &mut Vec<f64>) -> Result<()> {
        if x.len() != self.width || x.iter().any(|v| !v.is_finite()) {
            return Err(Error::Validation(
                "panel forecast requires complete finite driver values".into(),
            ));
        }
        let index = self
            .sectors
            .binary_search_by(|s| s.as_str().cmp(sector))
            .map_err(|_| Error::Validation(format!("unrepresented forecast sector {sector:?}")))?;
        out.extend_from_slice(x);
        if !self.within {
            for j in 1..self.sectors.len() {
                let active = index == j;
                out.push(f64::from(active));
                out.extend(
                    self.interactions
                        .iter()
                        .map(|&k| if active { x[k] } else { 0.0 }),
                );
            }
        }
        Ok(())
    }
}

/// Fitted terms and the exact retained residual history for moving-block draws.
#[derive(Debug)]
pub(crate) struct Model {
    pub terms: Vec<String>,
    pub coefficients: Vec<f64>,
    pub intercepts: BTreeMap<String, f64>,
    pub random: Option<crate::RandomIntercepts>,
    pub residuals: BTreeMap<(String, i32), f64>,
    pub issuer_count: usize,
    pub period_count: usize,
    pub std_errors: Vec<Option<f64>>,
    pub warnings: Vec<String>,
    design: Design,
}

/// Raw training rows shared before estimator-specific encoding and pruning.
pub(crate) struct Sample<'a> {
    rows: Vec<Row>,
    missing: usize,
    drivers: &'a [String],
    target: &'a Target,
    two_way: bool,
}

pub(crate) fn prepare<'a>(snapshot: &Snapshot<'_>, target: &'a Target) -> Result<Sample<'a>> {
    let drivers = &target
        .dynamics
        .as_ref()
        .ok_or_else(|| Error::Validation("missing panel driver specification".into()))?
        .names;
    let is_macro: Vec<_> = drivers
        .iter()
        .map(|name| snapshot.spec.macro_index(name).is_some())
        .collect();
    let mut rows = Vec::new();
    let mut missing = 0;
    for (&entity, member) in &snapshot.members {
        if member.holdout {
            continue;
        }
        let key = |t| (entity, target.name.as_str(), t);
        for (_, record) in snapshot
            .data
            .range(key(snapshot.start)..key(snapshot.day.origin))
        {
            check_workspace((rows.len() + 1).saturating_mul(drivers.len().saturating_add(16)))?;
            let features: Option<Vec<f64>> = drivers
                .iter()
                .zip(&is_macro)
                .map(|(name, &common)| {
                    let (source, t) = if common {
                        ("macro", record.period)
                    } else {
                        // The first in-window response cannot use a pre-window lag.
                        (
                            entity,
                            record
                                .period
                                .checked_sub(1)
                                .filter(|&t| t >= snapshot.start)?,
                        )
                    };
                    snapshot
                        .data
                        .get(&(source, name.as_str(), t))
                        .map(|r| r.value)
                })
                .collect();
            if let Some(x) = features {
                rows.push(Row {
                    entity: record.entity.clone(),
                    period: record.period,
                    sector: member.sector.clone(),
                    x,
                    y: record.value,
                });
            } else {
                missing += 1;
            }
        }
    }
    Ok(Sample {
        rows,
        missing,
        drivers,
        target,
        two_way: snapshot.spec.two_way,
    })
}

impl Sample<'_> {
    pub(crate) fn estimate(&self, name: &str) -> Result<Model> {
        let within = name == "within";
        if (within || name == "mixed") && self.drivers.contains(&self.target.name) {
            return Err(Error::Validation(
                "static issuer effects exclude lagged outcomes".into(),
            ));
        }
        let interactions: &[String] = if within {
            &[]
        } else {
            &self.target.interactions
        };
        let mut model = if name == "mixed" {
            self.mixed()?
        } else {
            fit(&self.rows, self.drivers, interactions, within, self.two_way)?
        };
        if self.missing > 0 {
            model.warnings.push(format!(
                "Excluded {} issuer-quarters with incomplete panel drivers.",
                self.missing
            ));
        }
        let pruned = self.rows.len() - model.residuals.len();
        if pruned > 0 {
            model
                .warnings
                .push(format!("Removed {pruned} singleton issuer-quarters."));
        }
        Ok(model)
    }

    fn mixed(&self) -> Result<Model> {
        let fit = crate::mixed_effects(&crate::MixedEffectsSpec {
            names: self.drivers.to_vec(),
            interactions: self.target.interactions.clone(),
            rows: self
                .rows
                .iter()
                .map(|row| crate::MixedObservation {
                    issuer: row.entity.clone(),
                    sector: row.sector.clone(),
                    x: row.x.clone(),
                    y: row.y,
                })
                .collect(),
        })?;
        let mut model = Model {
            design: Design::new(fit.sectors, self.drivers, &fit.interactions, false)?,
            terms: fit.terms,
            coefficients: fit.coefficients,
            intercepts: BTreeMap::new(),
            residuals: BTreeMap::new(),
            issuer_count: fit.random.effects.len(),
            period_count: self.rows.iter().map(|r| r.period).collect::<BTreeSet<_>>().len(),
            random: Some(fit.random),
            std_errors: Vec::new(),
            warnings: vec!["Mixed model uses independent Gaussian issuer and row errors. Clustered coefficient errors are unavailable.".into()],
        };
        for r in &self.rows {
            let prediction = model.predict(&r.sector, &r.entity, &r.x)?;
            model.residuals.insert(
                (r.entity.clone(), r.period),
                neumaier_sum([r.y, -prediction])?,
            );
        }
        Ok(model)
    }
}

/// Latest exposure in the frozen window strictly before the projected quarter.
pub(crate) fn exposure(series: &BTreeMap<i32, f64>, period: i32) -> Option<f64> {
    series.range(..period).next_back().map(|(_, v)| *v)
}

/// Use the same macro draw and exposure window as the focal projection.
pub(crate) fn subjects(
    snapshot: &Snapshot<'_>,
    target: &Target,
    macros: &[f64],
    period: i32,
) -> Vec<Subject> {
    let Some(dynamics) = &target.dynamics else {
        return Vec::new();
    };
    let positions: Vec<_> = dynamics
        .names
        .iter()
        .map(|name| snapshot.spec.macro_index(name))
        .collect();
    snapshot
        .members
        .values()
        .map(|m| Subject {
            entity: m.entity.clone(),
            sector: m.sector.clone(),
            comparable: m.comparable.clone(),
            holdout: m.holdout,
            x: dynamics
                .names
                .iter()
                .zip(&positions)
                .map(|(name, position)| match position {
                    Some(i) => macros.get(*i).copied(),
                    None => exposure(&snapshot.series(&m.entity, name), period),
                })
                .collect(),
        })
        .collect()
}

/// Estimate pooled sector slopes with optional interactions, or static
/// issuer effects. Cluster by issuer and optionally also by fiscal quarter.
pub(crate) fn fit(
    rows: &[Row],
    drivers: &[String],
    interactions: &[String],
    within: bool,
    two_way: bool,
) -> Result<Model> {
    check_names(drivers, true)?;
    check_names(interactions, false)?;
    if rows.is_empty() {
        return Err(Error::Validation(
            "no eligible panel forecast observations".into(),
        ));
    }
    check_workspace(rows.len().saturating_mul(32))?;
    let mut data: Vec<_> = rows.iter().collect();
    data.sort_unstable_by_key(|r| (r.entity.as_str(), r.period));
    if data
        .windows(2)
        .any(|p| p[0].entity == p[1].entity && p[0].period == p[1].period)
    {
        return Err(Error::Validation(
            "duplicate panel forecast issuer and quarter".into(),
        ));
    }
    let mut sectors = BTreeSet::new();
    let mut entities = Vec::with_capacity(rows.len());
    let mut periods = Vec::with_capacity(rows.len());
    let mut y = Vec::with_capacity(rows.len());
    let mut prior = None;
    let mut id = 0;
    for r in &data {
        if r.entity.trim().is_empty() || r.sector.trim().is_empty() || !r.y.is_finite() {
            return Err(Error::Validation(
                "panel forecast needs named issuers and sectors and finite targets".into(),
            ));
        }
        if prior != Some(r.entity.as_str()) {
            id += 1;
            prior = Some(r.entity.as_str());
        }
        entities.push(id);
        periods.push(r.period);
        sectors.insert(r.sector.as_str());
        y.push(r.y);
    }
    let width = drivers.len();
    let columns = if within {
        width
    } else {
        width.saturating_add((sectors.len() - 1).saturating_mul(1 + interactions.len()))
    };
    check_workspace(
        rows.len().saturating_mul(
            columns
                .saturating_add(1)
                .saturating_mul(14)
                .saturating_add(32),
        ),
    )?;
    let design = Design::new(
        sectors.into_iter().map(str::to_owned).collect(),
        drivers,
        interactions,
        within,
    )?;
    let mut x = Vec::with_capacity(rows.len() * columns);
    for r in &data {
        design.encode(&r.sector, &r.x, &mut x)?;
    }
    let covariance = if two_way {
        Covariance::Cr1TwoWay
    } else {
        Covariance::Cr1
    };
    let fitted = if within {
        fixed_effects(
            &x,
            &y,
            &FeSpec {
                names: drivers.to_vec(),
                panel: PanelIndex {
                    entities,
                    periods,
                    time_effects: false,
                },
                covariance,
                level: 0.95,
            },
        )?
        .fit
    } else {
        let names = design.terms(drivers);
        linear(
            &x,
            &y,
            &LinearSpec {
                periods: None,
                names,
                intercept: true,
                covariance,
                level: 0.95,
                weights: None,
                clusters: Some(entities),
                other_clusters: two_way.then_some(periods),
            },
        )?
    };
    let mut intercepts = BTreeMap::new();
    if within {
        // Recover each level on exactly the sample retained after singleton removal.
        for group in fitted
            .rows
            .chunk_by(|&i, &j| data[i].entity == data[j].entity)
        {
            let average = |values: Vec<f64>| -> Result<f64> {
                mean(&values)?.ok_or_else(|| Error::Internal("empty retained panel issuer".into()))
            };
            let y_bar = average(group.iter().map(|&i| data[i].y).collect())?;
            let mut terms = vec![y_bar];
            for (j, &b) in fitted.coefficients.iter().enumerate() {
                let x_bar = average(group.iter().map(|&i| data[i].x[j]).collect())?;
                terms.push(-b * x_bar);
            }
            intercepts.insert(data[group[0]].entity.clone(), neumaier_sum(terms)?);
        }
    }
    let period_count = fitted
        .rows
        .iter()
        .map(|&i| data[i].period)
        .collect::<BTreeSet<_>>()
        .len();
    let residuals = fitted
        .rows
        .iter()
        .zip(fitted.residuals)
        .map(|(&i, e)| ((data[i].entity.clone(), data[i].period), e))
        .collect();
    Ok(Model {
        design,
        intercepts,
        random: None,
        residuals,
        period_count,
        issuer_count: fitted
            .cluster_count
            .ok_or_else(|| Error::Internal("missing issuer cluster count".into()))?,
        terms: fitted.names,
        coefficients: fitted.coefficients,
        warnings: fitted.warnings,
        // Preserve the estimator's inferential mask. For an unidentified
        // cluster score, the square root of roundoff has no usable precision.
        std_errors: fitted
            .std_errors
            .into_iter()
            .zip(fitted.statistics)
            .map(|(se, statistic)| statistic.map(|_| se))
            .collect(),
    })
}

impl Model {
    pub(crate) fn predict(&self, sector: &str, entity: &str, x: &[f64]) -> Result<f64> {
        let mut row = Vec::with_capacity(self.coefficients.len());
        let intercept = if self.design.within {
            *self.intercepts.get(entity).ok_or_else(|| {
                Error::Validation(format!("no retained issuer effect for {entity:?}"))
            })?
        } else {
            row.push(1.0);
            match &self.random {
                Some(random) => random.offset(entity, sector)?.unwrap_or(0.0),
                None => 0.0,
            }
        };
        self.design.encode(sector, x, &mut row)?;
        neumaier_sum(
            std::iter::once(intercept)
                .chain(row.iter().zip(&self.coefficients).map(|(v, b)| v * b)),
        )
    }

    pub(crate) fn compare(
        &self,
        entity: &str,
        subjects: &[Subject],
        dollar: bool,
        higher_better: bool,
    ) -> Result<PeerComparison> {
        check_workspace(subjects.len().saturating_mul(24))?;
        let mut candidates = BTreeMap::new();
        for s in subjects {
            if s.entity.trim().is_empty() || candidates.insert(s.entity.as_str(), s).is_some() {
                return Err(Error::Validation(
                    "peer comparison requires unique named issuers".into(),
                ));
            }
        }
        let focal = candidates
            .remove(entity)
            .ok_or_else(|| Error::Validation("focal issuer missing from peer snapshot".into()))?;
        let project = |s: &Subject| {
            let x =
                s.x.as_deref()
                    .ok_or_else(|| Error::Validation("missing forecast drivers".into()))?;
            self.predict(&s.sector, &s.entity, x)
        };
        let forecast = project(focal)?;
        let mut excluded = BTreeMap::new();
        let mut peers = Vec::new();
        let mut predictions = Vec::new();
        for (id, peer) in candidates {
            if peer.holdout {
                excluded.insert(id.to_owned(), "held-out issuer".to_string());
            } else if peer.sector != focal.sector {
                excluded.insert(id.to_owned(), "different sector".to_string());
            } else if dollar
                && (focal.comparable.trim().is_empty() || peer.comparable != focal.comparable)
            {
                excluded.insert(
                    id.to_owned(),
                    "different or missing comparable group".to_string(),
                );
            } else {
                match project(peer) {
                    Ok(value) => {
                        peers.push(id.to_owned());
                        predictions.push(value);
                    }
                    Err(Error::Validation(message)) => {
                        excluded.insert(id.to_owned(), message);
                    }
                    Err(error) => return Err(error),
                }
            }
        }
        let median = median(&predictions)?;
        let difference = median.map(|m| neumaier_sum([forecast, -m])).transpose()?;
        let rank = median.map(|_| {
            1 + predictions
                .iter()
                .filter(|&&v| {
                    if higher_better {
                        v > forecast
                    } else {
                        v < forecast
                    }
                })
                .count()
        });
        Ok(PeerComparison {
            count: peers.len(),
            peers,
            excluded,
            median,
            difference,
            rank,
            higher_better,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Membership, QuarterlyForecastSpec, Release};

    fn close(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() <= 1e-10 + 1e-8 * expected.abs(),
            "{actual} vs {expected}"
        );
    }

    fn decision_case() -> QuarterlyForecastSpec {
        let mut spec: QuarterlyForecastSpec = serde_json::from_value(serde_json::json!({
            "issuers":["A","C"],
            "decisions":[{"id":"early","origin":4,"period_end":40,"decision":40,"cutoff":39,
                           "slot":"early","horizons":[0,1]}],
            "targets":[{"name":"cash","unit":"USD","higher_better":true,
                        "dynamics":{"names":["debt","demand"],"orders":[{"p":0,"q":0}]}}],
            "drivers":[{"name":"demand","unit":"decimal"}],
            "window":3, "models":["pooled"], "releases":[]
        }))
        .unwrap();
        let release = |entity: &str, name: &str, period: i32, available: i32, value: f64| Release {
            id: format!("{entity}-{name}-{period}-{available}"),
            entity: entity.into(),
            name: name.into(),
            period,
            period_end: 10 * period,
            available,
            value,
        };
        for t in 0..=3 {
            spec.releases
                .push(release("macro", "demand", t, 10 * t + 3, f64::from(t)));
        }
        for (issuer, debt) in [("A", 1.), ("B", 2.), ("C", 3.)] {
            spec.membership.push(Membership {
                id: format!("{issuer}-init"),
                entity: issuer.into(),
                sector: "S".into(),
                comparable: "small".into(),
                available: 0,
                active: true,
                holdout: issuer == "C",
            });
            for t in -1..=3 {
                spec.releases.push(release(
                    issuer,
                    "debt",
                    t,
                    10 * t + 1,
                    if t == 3 { debt + 4. } else { debt },
                ));
            }
            for t in 0..=3 {
                let y = if t == 0 || issuer == "C" {
                    1e9
                } else {
                    1. + 2. * f64::from(t) + 3. * debt
                };
                spec.releases
                    .push(release(issuer, "cash", t, 10 * t + 1, y));
            }
        }
        spec.releases.push(release("A", "cash", 1, 60, 1e9));
        spec.releases.push(release("A", "debt", 1, 60, 1e9));
        spec.membership.push(Membership {
            id: "B-exit".into(),
            entity: "B".into(),
            sector: "S".into(),
            comparable: "small".into(),
            available: 50,
            active: false,
            holdout: false,
        });
        spec
    }

    #[test]
    fn preparation_freezes_memberships_revisions_and_local_exposures_at_the_cutoff() {
        let mut spec = decision_case();
        let d = &spec.decisions[0];
        let target = &spec.targets[0];
        let sample = prepare(&Snapshot::new(&spec, d), target).unwrap();
        // The window starts at 1. Quarter 1 cash would require quarter 0 debt.
        assert_eq!(sample.missing, 2);
        assert_eq!(
            sample
                .rows
                .iter()
                .map(|r| (r.entity.as_str(), r.period, r.x.as_slice(), r.y))
                .collect::<Vec<_>>(),
            [
                ("A", 2, &[1., 2.][..], 8.),
                ("A", 3, &[1., 3.][..], 10.),
                ("B", 2, &[2., 2.][..], 11.),
                ("B", 3, &[2., 3.][..], 13.)
            ]
        );
        let model = sample.estimate("pooled").unwrap();
        assert_eq!(model.residuals.len(), 4);
        assert_eq!(model.issuer_count, 2);
        assert_eq!(model.terms, ["intercept", "debt", "demand"]);
        for (&actual, expected) in model.coefficients.iter().zip([1., 3., 2.]) {
            close(actual, expected);
        }
        let peers = subjects(&Snapshot::new(&spec, d), target, &[4.], d.origin);
        assert_eq!(peers[0].x, Some(vec![5., 4.]));
        let a = model.compare("A", &peers, true, true).unwrap();
        assert_eq!(a.peers, ["B"]);
        close(a.median.unwrap(), 27.);
        close(a.difference.unwrap(), -3.);
        let holdout = model.compare("C", &peers, true, true).unwrap();
        assert_eq!(holdout.peers, ["A", "B"]);
        close(holdout.difference.unwrap(), 4.5);
        let mut later = d.clone();
        later.cutoff = 51;
        later.decision = 52;
        let current = Snapshot::new(&spec, &later);
        let eligible = prepare(&current, target).unwrap();
        assert_eq!(eligible.rows.len(), 2);
        assert!(eligible.rows.iter().all(|r| r.entity == "A"));
        let exited = subjects(&current, target, &[4.], later.origin);
        assert_eq!(model.compare("A", &exited, true, true).unwrap().count, 0);
        for entry in &mut spec.releases {
            if entry.available > d.cutoff || entry.entity == "C" {
                entry.value *= -100.;
            }
        }
        spec.membership.last_mut().unwrap().sector = "reclassified".into();
        spec.releases.reverse();
        spec.membership.reverse();
        let replay = prepare(&Snapshot::new(&spec, d), target)
            .unwrap()
            .estimate("pooled")
            .unwrap();
        assert_eq!(replay.coefficients, model.coefficients);
        let peers = subjects(&Snapshot::new(&spec, d), target, &[4.], d.origin);
        assert_eq!(replay.compare("A", &peers, true, true).unwrap(), a);
    }

    #[test]
    fn peer_comparison_uses_the_projection_window_and_exposure_lag() {
        let mut spec = decision_case();
        spec.decisions[0].cutoff = 45;
        spec.decisions[0].decision = 46;
        spec.releases.push(Release {
            id: "A-debt-4-41".into(),
            entity: "A".into(),
            name: "debt".into(),
            period: 4,
            period_end: 40,
            available: 41,
            value: 77.,
        });
        // C is a candidate whose last exposure predates the forecast window.
        spec.membership[2].holdout = false;
        spec.releases.retain(|r| r.entity != "C" || r.period < 1);
        let day = &spec.decisions[0];
        let target = &spec.targets[0];
        let snapshot = Snapshot::new(&spec, day);
        let model = prepare(&snapshot, target)
            .unwrap()
            .estimate("pooled")
            .unwrap();
        let equation = crate::forecast::projection::Equation::new(
            &snapshot,
            "A",
            target,
            &mut snapshot.evidence(),
        );
        for (period, expected) in [(4, 24.), (5, 240.)] {
            let comparison = equation.compare(&snapshot, &model, &[4.], period).unwrap();
            assert_eq!(comparison.peers, ["B"]);
            assert_eq!(comparison.excluded["C"], "missing forecast drivers");
            let point = equation.panel_point(&model, "S", period, &[4.]).unwrap();
            close(point, expected);
            close(
                comparison.median.unwrap() + comparison.difference.unwrap(),
                point,
            );
        }
    }

    #[test]
    fn missing_quarter_is_not_compressed_into_a_shorter_exposure_lag() {
        let mut spec = decision_case();
        spec.window = Some(4);
        spec.releases
            .retain(|r| !(r.entity == "A" && r.name == "debt" && r.period == 1));
        let snapshot = Snapshot::new(&spec, &spec.decisions[0]);
        let fitted = prepare(&snapshot, &spec.targets[0])
            .unwrap()
            .estimate("pooled")
            .unwrap();
        assert_eq!(fitted.residuals.len(), 5);
        assert!(!fitted.residuals.contains_key(&("A".to_owned(), 2)));
        assert!(
            fitted
                .warnings
                .iter()
                .any(|w| w.contains("incomplete panel drivers"))
        );
        let no_macro = subjects(&snapshot, &spec.targets[0], &[], snapshot.day.origin);
        assert!(no_macro.iter().all(|s| s.x.is_none()));
        spec.targets[0].dynamics.as_mut().unwrap().names = vec!["cash".into()];
        let snapshot = Snapshot::new(&spec, &spec.decisions[0]);
        let err = prepare(&snapshot, &spec.targets[0])
            .unwrap()
            .estimate("within")
            .unwrap_err();
        assert!(err.to_string().contains("exclude lagged outcomes"));
    }

    fn pooled_rows() -> Vec<Row> {
        // Symmetric issuer offsets leave y=10+x and y=20+3x as group means.
        let mut rows = Vec::new();
        for (sector, level, slope) in [("A", 10., 1.), ("B", 20., 3.)] {
            for (name, shock) in [("small", -1.), ("large", 1.)] {
                for period in 1..=4 {
                    let x = f64::from(period);
                    rows.push(Row {
                        entity: format!("{sector}-{name}"),
                        period,
                        sector: sector.into(),
                        x: vec![x],
                        y: level + slope * x + shock,
                    });
                }
            }
        }
        rows
    }

    #[test]
    fn pooled_interactions_apply_to_new_borrowers_in_a_represented_sector() {
        let mut rows = pooled_rows();
        let names = ["orders".into()];
        let fitted = fit(&rows, &names, &names, false, false).unwrap();
        assert_eq!(
            fitted.terms,
            ["intercept", "orders", "sector[B]", "sector[B] × orders"]
        );
        assert_eq!((fitted.issuer_count, fitted.period_count), (4, 4));
        for (&term, expected) in fitted.coefficients.iter().zip([10., 1., 10., 2.]) {
            close(term, expected);
        }
        close(fitted.predict("A", "holdout", &[5.]).unwrap(), 15.);
        close(fitted.predict("B", "holdout", &[5.]).unwrap(), 35.);
        assert!(fitted.predict("C", "holdout", &[5.]).is_err());
        assert!(fitted.predict("A", "holdout", &[]).is_err());
        close(fitted.residuals[&("B-large".into(), 3)], 1.);
        rows.reverse();
        let reordered = fit(&rows, &names, &names, false, false).unwrap();
        assert_eq!(reordered.coefficients, fitted.coefficients);
        assert_eq!(reordered.residuals, fitted.residuals);
        assert!(fit(&rows, &names, &["absent".into()], false, false).is_err());
        assert!(fit(&rows[..8], &names, &names, false, false).is_err());
        assert!(fit(&rows, &names, &names, true, false).is_err());
        rows.push(rows[0].clone());
        assert!(fit(&rows, &names, &[], false, false).is_err());
    }

    #[test]
    fn static_levels_and_residuals_match_explicit_dummies_after_singleton_removal() {
        let mut rows = Vec::new();
        let mut explicit = Vec::new();
        let mut groups = Vec::new();
        let mut y = Vec::new();
        for (id, entity) in ["A", "B", "C"].into_iter().enumerate() {
            for (quarter, noise) in [1., -2., 1.].into_iter().enumerate() {
                let x = quarter as f64 - 1.;
                let target = 10. * (id + 1) as f64 + (id + 1) as f64 * x + noise;
                explicit.push(x);
                explicit.extend((0..3).map(|j| f64::from(id == j)));
                y.push(target);
                groups.push(id as i32);
                rows.push(Row {
                    entity: entity.into(),
                    sector: "S".into(),
                    period: quarter as i32,
                    x: vec![x],
                    y: target,
                });
            }
        }
        let direct = linear(
            &explicit,
            &y,
            &LinearSpec {
                periods: None,
                names: ["x", "A", "B", "C"].map(str::to_owned).to_vec(),
                intercept: false,
                covariance: Covariance::Cr1,
                level: 0.95,
                weights: None,
                clusters: Some(groups),
                other_clusters: None,
            },
        )
        .unwrap();
        rows.push(Row {
            entity: "D".into(),
            sector: "S".into(),
            period: 7,
            x: vec![777.],
            y: 111.,
        });
        rows.reverse();
        let model = fit(&rows, &["x".into()], &[], true, false).unwrap();
        assert_eq!((model.issuer_count, model.period_count), (3, 3));
        assert_eq!(model.residuals.len(), 9);
        assert_eq!(model.intercepts.len(), 3);
        close(model.coefficients[0], 2.);
        close(model.coefficients[0], direct.coefficients[0]);
        close(model.std_errors[0].unwrap(), direct.std_errors[0]);
        for (j, entity) in ["A", "B", "C"].into_iter().enumerate() {
            close(model.intercepts[entity], 10. * (j + 1) as f64);
            close(model.intercepts[entity], direct.coefficients[j + 1]);
            close(
                model.predict("S", entity, &[3.]).unwrap(),
                direct.coefficients[j + 1] + 6.,
            );
            for t in 0..3 {
                close(
                    model.residuals[&(entity.into(), t)],
                    direct.residuals[3 * j + t as usize],
                );
            }
        }
        for entity in ["D", "holdout"] {
            assert!(model.predict("S", entity, &[3.]).is_err());
        }
        let two_way = fit(&rows, &["x".into()], &[], true, true).unwrap();
        // Sum of squared scores by issuer, quarter and cell is 8, 18, 10.
        // Correct by G/(G-1) × 8/5 and divide by (sum of x²)^2 = 36.
        // Confirmed with R 4.6.1 and sandwich 3.1.3 on the retained rows:
        // vcovCL(lm(y~0+issuer+x), cluster=cbind(issuer,t), type="HC1",
        //        cadjust=TRUE, multi0=FALSE, fix=FALSE)["x","x"] = 37/30.
        close(
            two_way.std_errors[0].unwrap().powi(2),
            (2.4 * (8. + 18.) - 1.8 * 10.) / 36.,
        );
        close(two_way.predict("S", "B", &[3.]).unwrap(), 26.);
    }

    #[test]
    fn peer_comparison_respects_size_support_direction_and_snapshot() {
        let names = ["exposure".into()];
        let model = fit(&pooled_rows(), &names, &names, false, false).unwrap();
        let borrower = |name: &str, sector: &str, size: &str, exposure: Option<f64>| Subject {
            entity: name.into(),
            sector: sector.into(),
            comparable: size.into(),
            holdout: false,
            x: exposure.map(|v| vec![v]),
        };
        let mut members = vec![
            borrower("new", "A", "small", Some(2.)),
            borrower("exit", "A", "small", Some(5.)),
            borrower("a", "A", "small", Some(1.)),
            borrower("b", "A", "small", Some(2.)),
            borrower("larger", "A", "large", Some(4.)),
            borrower("incomplete", "A", "small", None),
            borrower("other", "B", "small", Some(1.)),
        ];
        let frozen = model.compare("new", &members, true, true).unwrap();
        assert_eq!(frozen.peers, ["a", "b", "exit"]);
        assert_eq!(frozen.count, 3);
        assert_eq!(frozen.excluded.len(), 3);
        assert_eq!(frozen.rank, Some(2));
        close(frozen.median.unwrap(), 12.);
        close(frozen.difference.unwrap(), 0.);
        let normalized = model.compare("new", &members, false, true).unwrap();
        assert_eq!(normalized.count, 4);
        assert_eq!(normalized.rank, Some(3));
        close(normalized.median.unwrap(), 13.);
        close(normalized.difference.unwrap(), -1.);
        members.remove(1);
        let after_exit = model.compare("new", &members, true, false).unwrap();
        assert_eq!(after_exit.peers, ["a", "b"]);
        assert_eq!(after_exit.rank, Some(2));
        close(after_exit.median.unwrap(), 11.5);
        assert_eq!(frozen.peers, ["a", "b", "exit"]);
        let unsupported = model.compare("new", &members[..1], true, true).unwrap();
        assert_eq!(
            (unsupported.count, unsupported.rank, unsupported.median),
            (0, None, None)
        );
        members.push(members[0].clone());
        assert!(model.compare("new", &members, true, true).is_err());
    }

    #[test]
    fn a_failed_two_way_covariance_does_not_substitute_issuer_clustering() {
        let mut rows = Vec::new();
        for (entity, sign) in [("A", 1.), ("B", -1.)] {
            for (q, noise) in [1., -2., 1.].into_iter().enumerate() {
                let x = q as f64 - 1.;
                rows.push(Row {
                    entity: entity.into(),
                    sector: "S".into(),
                    period: q as i32,
                    x: vec![x],
                    y: 2. * x + sign * noise,
                });
            }
        }
        assert!(fit(&rows, &["x".into()], &[], true, false).is_ok());
        let error = fit(&rows, &["x".into()], &[], true, true).unwrap_err();
        assert!(error.to_string().contains("two-way cluster covariance"));
    }
}
