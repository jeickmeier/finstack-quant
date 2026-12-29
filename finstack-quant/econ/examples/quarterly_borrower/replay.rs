//! Decision-by-decision replay over the public forecasting kernels.

use finstack_quant_econ::{
    ArdlFit, ArdlOrder, ArdlPredictionSpec, ArdlSimulationSpec, ArdlSpec, ArimaSpec, BridgeRule,
    Combination, CombinationHistory, CombinationSpec, ConditionalVarFit, ConditionalVarSpec,
    DriverSpliceSpec, FiscalPeriod, ForecastActual, ForecastEvaluation, ForecastEvaluationSpec,
    ForecastLoss, ForecastPoint, ForecastSchedule, InitialMoments, MacroPath, MonthlyRelease,
    NowcastSpec, QuantileSpec, Release, ReleasePolicy, ReleaseRow, ReleasesAsOfSpec, Scenario,
    SimulationSpec, ardl, arima, combine_forecasts, conditional_var, evaluate_forecasts, nowcast,
    predict_ardl, predict_quantile, quantile, releases_as_of, simulate_ardl, splice_drivers,
};
use serde::Deserialize;
use std::collections::BTreeMap;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Rows = Vec<(i32, Vec<f64>)>;

pub const ISSUER: &str = "Juniper Packaging";
pub const Q4: i32 = 2025 * 4 + 3;
/// 6 March 2026, when the Q4 revision was published.
pub const AS_OF: i32 = 20518;
/// Models scored together. The supplied estimate covers one quarter only.
pub const SCORED: [&str; 7] = [
    "management",
    "seasonal",
    "dynamic",
    "arima",
    "quantile",
    "equal",
    "inverse_mse",
];
const PROVIDERS: [&str; 2] = ["management", "supplied"];

#[derive(Clone, Deserialize)]
pub struct Decision {
    pub id: String,
    pub origin: i32,
    pub decision: i32,
    pub cutoff: i32,
    pub slot: String,
    pub horizons: Vec<i32>,
    pub previous_cutoff: Option<i32>,
}

#[derive(Clone, Deserialize)]
struct Dynamics {
    names: Vec<String>,
    orders: Vec<ArdlOrder>,
    seasonal: bool,
}

#[derive(Clone, Deserialize)]
struct Target {
    name: String,
    dynamics: Dynamics,
}

#[derive(Clone, Deserialize)]
struct Bridge {
    monthly: Vec<MonthlyRelease>,
    rules: Vec<BridgeRule>,
    min_history: usize,
    min_errors: usize,
}

#[derive(Clone, Deserialize)]
struct NamedCombination {
    name: String,
    spec: Combination,
}

#[derive(Clone, Deserialize)]
pub struct Fixture {
    calendar: Vec<FiscalPeriod>,
    pub decisions: Vec<Decision>,
    targets: Vec<Target>,
    models: Vec<String>,
    combinations: Vec<NamedCombination>,
    scenarios: Vec<Scenario>,
    pub simulation: SimulationSpec,
    max_lags: usize,
    pub guidance: Vec<Release>,
    nowcast: Bridge,
    pub releases: Vec<Release>,
}

impl Fixture {
    pub fn load() -> Result<Self> {
        Ok(serde_json::from_str(include_str!(
            "../quarterly_borrower.json"
        ))?)
    }
}

/// Everything about the borrower and the economy visible at one cutoff.
struct Snapshot {
    macro_rows: Rows,
    filed: BTreeMap<i32, f64>,
    filing_ids: BTreeMap<i32, String>,
    plans: BTreeMap<i32, ReleaseRow>,
}

/// The fixture's dated releases, read only through an information cutoff.
pub struct Archive {
    fixture: Fixture,
    calendar: BTreeMap<i32, i32>,
    dynamics: Dynamics,
    economy: ReleasesAsOfSpec,
    filings: ReleasesAsOfSpec,
    guidance: ReleasesAsOfSpec,
    snapshots: BTreeMap<i32, Snapshot>,
}

impl Archive {
    pub fn new(fixture: Fixture) -> Result<Self> {
        let calendar: BTreeMap<_, _> = fixture
            .calendar
            .iter()
            .map(|c| (c.period, c.period_end))
            .collect();
        let last = *calendar.keys().next_back().ok_or("empty calendar")?;
        let dynamics = fixture
            .targets
            .iter()
            .find(|t| t.name == "fcf")
            .ok_or("missing cash-flow target")?
            .dynamics
            .clone();
        let select = |releases: &[Release], entity: &str, names: Vec<String>| ReleasesAsOfSpec {
            releases: releases.to_vec(),
            entity: entity.into(),
            names,
            last,
            cutoff: 0,
        };
        Ok(Self {
            economy: select(&fixture.releases, "macro", dynamics.names.clone()),
            filings: select(&fixture.releases, ISSUER, vec!["fcf".into()]),
            guidance: select(
                &fixture.guidance,
                ISSUER,
                PROVIDERS.map(|p| format!("fcf_{p}")).to_vec(),
            ),
            calendar,
            dynamics,
            fixture,
            snapshots: BTreeMap::new(),
        })
    }

    fn period_end(&self, period: i32) -> Result<i32> {
        Ok(*self
            .calendar
            .get(&period)
            .ok_or("quarter outside the fiscal calendar")?)
    }

    /// Read the archive once per cutoff. Quantile rows revisit earlier cutoffs.
    fn load(&mut self, cutoff: i32) -> Result<()> {
        if self.snapshots.contains_key(&cutoff) {
            return Ok(());
        }
        for spec in [&mut self.economy, &mut self.filings, &mut self.guidance] {
            spec.cutoff = cutoff;
        }
        let mut snapshot = Snapshot {
            macro_rows: releases_as_of(&self.economy)?
                .into_iter()
                .filter_map(|r| Some((r.period, r.values.into_iter().collect::<Option<_>>()?)))
                .collect(),
            filed: BTreeMap::new(),
            filing_ids: BTreeMap::new(),
            plans: releases_as_of(&self.guidance)?
                .into_iter()
                .map(|r| (r.period, r))
                .collect(),
        };
        for mut row in releases_as_of(&self.filings)? {
            if let (Some(value), Some(id)) = (row.values[0], row.ids[0].take()) {
                snapshot.filed.insert(row.period, value);
                snapshot.filing_ids.insert(row.period, id);
            }
        }
        self.snapshots.insert(cutoff, snapshot);
        Ok(())
    }

    fn at(&self, cutoff: i32) -> Result<&Snapshot> {
        Ok(self
            .snapshots
            .get(&cutoff)
            .ok_or("snapshot was not loaded")?)
    }
}

/// One review: visible history, driver paths and the fitted borrower equation.
pub struct Review {
    pub history: Rows,
    pub filed: Vec<(i32, f64)>,
    pub outlook: ConditionalVarFit,
    pub fit: ArdlFit,
    pub end: i32,
}

/// Estimate the pending macro quarters, project the drivers and fit the borrower equation.
pub fn review(archive: &mut Archive, day: &Decision) -> Result<Review> {
    archive.load(day.cutoff)?;
    let seen = archive.at(day.cutoff)?;
    let fixture = &archive.fixture;
    let history = seen.macro_rows.clone();
    let names = archive.dynamics.names.clone();
    let end = day.origin + day.horizons.iter().max().ok_or("no horizons")?;
    let bridge = nowcast(&NowcastSpec {
        entity: "macro".into(),
        targets: names.clone(),
        releases: archive.economy.releases.clone(),
        factor: None,
        monthly: fixture.nowcast.monthly.clone(),
        rules: fixture.nowcast.rules.clone(),
        calendar: fixture.calendar.clone(),
        first: history.last().ok_or("no macro history")?.0 + 1,
        last: day.origin,
        period_end: archive.period_end(day.origin)?,
        cutoff: day.cutoff,
        previous_cutoff: day.previous_cutoff,
        window: None,
        min_history: fixture.nowcast.min_history,
        min_errors: fixture.nowcast.min_errors,
    })?;
    let covariance = bridge.covariance.ok_or_else(|| {
        format!(
            "No joint nowcast uncertainty: {}",
            bridge.reason.unwrap_or_default()
        )
    })?;
    let outlook = conditional_var(&ConditionalVarSpec {
        names: names.clone(),
        history: history.clone(),
        initial: Some(InitialMoments {
            mean: bridge
                .means
                .into_iter()
                .collect::<Option<_>>()
                .ok_or("incomplete nowcast")?,
            covariance,
        }),
        current: day.origin,
        end,
        max_lags: fixture.max_lags,
        scenarios: fixture.scenarios.clone(),
    })?;
    let periods: Vec<_> = history.iter().map(|(p, _)| *p).collect();
    let x: Vec<_> = history.iter().flat_map(|(_, row)| row).copied().collect();
    let y: Vec<_> = periods.iter().map(|p| seen.filed.get(p).copied()).collect();
    let fit = ardl(
        &x,
        &y,
        &periods,
        &ArdlSpec {
            names,
            orders: archive.dynamics.orders.clone(),
            seasonal: archive.dynamics.seasonal,
            start: None,
        },
    )?;
    Ok(Review {
        history,
        filed: seen.filed.iter().map(|(&p, &v)| (p, v)).collect(),
        outlook,
        fit,
        end,
    })
}

/// Projected quarter with its simulated central 80% range.
pub struct Step {
    pub period: i32,
    pub mean: f64,
    pub p10: Option<f64>,
    pub p50: Option<f64>,
    pub p90: Option<f64>,
}

/// Project the borrower along one driver path.
pub fn project(
    review: &Review,
    path: &MacroPath,
    simulation: &SimulationSpec,
) -> Result<Vec<Step>> {
    let drivers = splice_drivers(&DriverSpliceSpec {
        names: review.fit.spec.names.clone(),
        drivers: review.history.clone(),
        path: path.clone(),
        end: review.end,
    })?;
    let point = predict_ardl(
        &review.fit,
        &ArdlPredictionSpec {
            history: review.filed.clone(),
            drivers,
            end: review.end,
        },
    )?;
    let draws = simulate_ardl(&ArdlSimulationSpec {
        fit: review.fit.clone(),
        history: review.filed.clone(),
        drivers: review.history.clone(),
        path: path.clone(),
        end: review.end,
        macro_innovations: None,
        simulation: *simulation,
    })?;
    assert_eq!(point.periods.len(), draws.steps.len());
    Ok(point
        .periods
        .into_iter()
        .zip(point.mean)
        .zip(draws.steps)
        .map(|((period, mean), s)| Step {
            period,
            mean,
            p10: s.p10,
            p50: s.p50,
            p90: s.p90,
        })
        .collect())
}

fn dynamic(
    archive: &mut Archive,
    day: &Decision,
    simulation: &SimulationSpec,
) -> Result<BTreeMap<i32, ForecastPoint>> {
    let review = review(archive, day)?;
    let steps = project(&review, &review.outlook.paths[0], simulation)?;
    Ok(steps
        .into_iter()
        .map(|s| {
            let point = ForecastPoint {
                value: Some(s.mean),
                p10: s.p10,
                p50: s.p50,
                p90: s.p90,
                ..ForecastPoint::default()
            };
            (s.period, point)
        })
        .collect())
}

fn univariate(archive: &Archive, day: &Decision) -> Result<BTreeMap<i32, ForecastPoint>> {
    let filed = &archive.at(day.cutoff)?.filed;
    let last = *filed.keys().next_back().ok_or("no filed cash flow")?;
    let end = day.origin + day.horizons.iter().max().ok_or("no horizons")?;
    let fit = arima(
        &filed.values().copied().collect::<Vec<_>>(),
        &ArimaSpec {
            p: 4,
            d: 0,
            q: 0,
            intercept: true,
            select_p: true,
            horizon: usize::try_from(end - last)?,
        },
    )?;
    Ok((last + 1..)
        .zip(fit.forecasts)
        .map(|(period, value)| {
            let point = ForecastPoint {
                value: Some(value),
                ..ForecastPoint::default()
            };
            (period, point)
        })
        .collect())
}

/// Regress past outcomes on what was visible at the same point of each earlier quarter.
fn direct_quantile(archive: &mut Archive, day: &Decision, horizon: i32) -> Result<ForecastPoint> {
    let offset = day.cutoff - archive.period_end(day.origin)?;
    let origins: Vec<_> = archive
        .calendar
        .range(..=day.origin)
        .map(|(&p, &e)| (p, e))
        .collect();
    for (_, end) in &origins {
        archive.load(end + offset)?;
    }
    let now = archive.at(day.cutoff)?;
    let filing_lag = day.origin - now.filed.keys().next_back().ok_or("no filed cash flow")?;
    let macro_lag = day.origin - now.macro_rows.last().ok_or("no macro history")?.0;
    let predictors = |origin: i32, end: i32| -> Result<Option<Vec<f64>>> {
        let seen = archive.at(end + offset)?;
        let drivers = seen
            .macro_rows
            .iter()
            .find(|(p, _)| *p == origin - macro_lag);
        Ok(seen
            .filed
            .get(&(origin - filing_lag))
            .zip(drivers)
            .map(|(&filed, (_, row))| [&[filed], row.as_slice()].concat()))
    };
    let (mut x, mut y) = (Vec::new(), Vec::new());
    for &(origin, end) in origins.iter().filter(|(p, _)| *p < day.origin) {
        if let Some(&outcome) = now.filed.get(&(origin + horizon))
            && let Some(row) = predictors(origin, end)?
        {
            x.extend(row);
            y.push(outcome);
        }
    }
    let names = [vec!["last_fcf".to_owned()], archive.dynamics.names.clone()].concat();
    let fit = quantile(
        &x,
        &y,
        &QuantileSpec {
            names: names.clone(),
            intercept: true,
            quantiles: vec![0.1, 0.5, 0.9],
            bootstrap: None,
        },
    )?;
    let current = predictors(day.origin, archive.period_end(day.origin)?)?
        .ok_or("current predictors are not published")?;
    let result = predict_quantile(&fit, &current, &names)?;
    let [low, middle, high] = [0, 1, 2].map(|i| Some(result.predictions[i][0]));
    let point = ForecastPoint {
        value: middle,
        p50: middle,
        ..ForecastPoint::default()
    };
    Ok(if result.crossings > 0 {
        ForecastPoint {
            crossed: true,
            ..point
        }
    } else {
        ForecastPoint {
            p10: low,
            p90: high,
            ..point
        }
    })
}

fn failed(reason: impl ToString) -> ForecastPoint {
    ForecastPoint {
        reason: Some(reason.to_string()),
        ..ForecastPoint::default()
    }
}

/// Weight the components on earlier decisions whose outcomes are visible now.
fn combine(
    archive: &Archive,
    day: &Decision,
    item: &ForecastSchedule,
    combination: &Combination,
    book: &Book,
) -> Result<ForecastPoint> {
    let value = |id: &str, model: &str| {
        book.forecasts
            .iter()
            .find(|f| f.schedule_id == id && f.model == model)
            .and_then(|f| f.value)
    };
    let values = |id: &str| -> Vec<_> { combination.models.iter().map(|m| value(id, m)).collect() };
    let current = values(&item.id);
    let missing: Vec<_> = combination
        .models
        .iter()
        .zip(&current)
        .filter(|(_, v)| v.is_none())
        .map(|(m, _)| m.as_str())
        .collect();
    if !missing.is_empty() {
        return Ok(failed(format!("No forecast from {}", missing.join(", "))));
    }
    let filed = &archive.at(day.cutoff)?.filed;
    let result = combine_forecasts(&CombinationSpec {
        combination: combination.clone(),
        history: book
            .schedule
            .iter()
            .filter(|s| {
                s.decision < day.decision
                    && s.slot == item.slot
                    && s.period - s.origin == item.period - item.origin
            })
            .map(|s| CombinationHistory {
                decision: s.decision,
                actual: filed.get(&s.period).copied(),
                forecasts: values(&s.id),
            })
            .collect(),
        current: Some(current),
        draws: None,
        probabilities: None,
    })?;
    Ok(match result.point {
        None => failed(result.fit.reason.unwrap_or_default()),
        value => ForecastPoint {
            value,
            ..ForecastPoint::default()
        },
    })
}

/// Issued forecasts with the schedule they answer, ready for `evaluate_forecasts`.
#[derive(Clone, Default)]
pub struct Book {
    pub schedule: Vec<ForecastSchedule>,
    pub forecasts: Vec<ForecastPoint>,
}

/// Issue every forecast at each decision, using only releases visible at its cutoff.
///
/// `book` holds earlier decisions, which supply the combination weights. An
/// attempt without a forecast keeps a null value and its reason.
pub fn replay(
    archive: &mut Archive,
    decisions: &[Decision],
    simulation: &SimulationSpec,
    mut book: Book,
) -> Result<Book> {
    let models = archive.fixture.models.clone();
    let combinations = archive.fixture.combinations.clone();
    for day in decisions {
        archive.load(day.cutoff)?;
        let paths = BTreeMap::from([
            ("dynamic", dynamic(archive, day, simulation)),
            ("arima", univariate(archive, day)),
        ]);
        for &horizon in &day.horizons {
            let period = day.origin + horizon;
            let item = ForecastSchedule {
                id: format!("{}-h{horizon}", day.id),
                issuer: ISSUER.into(),
                cohort: ISSUER.into(),
                target: "fcf".into(),
                unit: "USD".into(),
                slot: day.slot.clone(),
                scenario: "base".into(),
                origin: day.origin,
                origin_end: archive.period_end(day.origin)?,
                period,
                period_end: archive.period_end(period)?,
                decision: day.decision,
                cutoff: day.cutoff,
            };
            let direct = direct_quantile(archive, day, horizon);
            let seen = archive.at(day.cutoff)?;
            let last = *seen.filed.keys().next_back().ok_or("no filed cash flow")?;
            let based = |point: ForecastPoint, base: i32| -> Result<ForecastPoint> {
                Ok(ForecastPoint {
                    base_period: Some(base),
                    base_id: Some(seen.filing_ids[&base].clone()),
                    steps: Some(usize::try_from(period - base)?),
                    ..point
                })
            };
            let mut direct = Some(direct.unwrap_or_else(failed));
            let mut issued = Vec::with_capacity(models.len());
            for model in &models {
                let mut issue_day = day.cutoff;
                let point = match model.as_str() {
                    "seasonal" => match seen.filed.get(&(period - 4)) {
                        Some(&value) => based(
                            ForecastPoint {
                                value: Some(value),
                                ..ForecastPoint::default()
                            },
                            period - 4,
                        )?,
                        None => failed("No year-ago filing published by the cutoff"),
                    },
                    "dynamic" | "arima" => {
                        let point = match &paths[model.as_str()] {
                            Ok(path) => path[&period].clone(),
                            Err(reason) => failed(reason),
                        };
                        based(point, last)?
                    }
                    "quantile" => based(direct.take().ok_or("quantile listed twice")?, last)?,
                    provider => {
                        let column = PROVIDERS
                            .iter()
                            .position(|p| *p == provider)
                            .ok_or("unknown forecast model")?;
                        let plan = seen.plans.get(&period);
                        match plan.and_then(|r| r.values[column].zip(r.available[column])) {
                            Some((value, available)) => {
                                issue_day = available;
                                ForecastPoint {
                                    value: Some(value),
                                    ..ForecastPoint::default()
                                }
                            }
                            None => failed("No guidance published by the cutoff"),
                        }
                    }
                };
                issued.push(ForecastPoint {
                    schedule_id: item.id.clone(),
                    model: model.clone(),
                    issued: issue_day,
                    ..point
                });
            }
            book.forecasts.extend(issued);
            for combination in &combinations {
                let point = combine(archive, day, &item, &combination.spec, &book)?;
                book.forecasts.push(ForecastPoint {
                    schedule_id: item.id.clone(),
                    model: combination.name.clone(),
                    issued: day.cutoff,
                    ..point
                });
            }
            book.schedule.push(item);
        }
    }
    Ok(book)
}

/// Score the named models on their common sample of published outcomes.
pub fn score(
    archive: &Archive,
    book: &Book,
    models: &[&str],
    policy: ReleasePolicy,
) -> Result<ForecastEvaluation> {
    Ok(evaluate_forecasts(&ForecastEvaluationSpec {
        as_of: AS_OF,
        models: models.iter().map(|m| (*m).to_owned()).collect(),
        loss: ForecastLoss::Absolute,
        policy,
        bootstrap: None,
        schedule: book.schedule.clone(),
        forecasts: book
            .forecasts
            .iter()
            .filter(|f| models.contains(&f.model.as_str()))
            .cloned()
            .collect(),
        actuals: archive
            .filings
            .releases
            .iter()
            .filter(|r| r.entity == ISSUER && r.name == "fcf")
            .map(|r| ForecastActual {
                id: r.id.clone(),
                issuer: ISSUER.into(),
                target: "fcf".into(),
                period: r.period,
                available: r.available,
                value: r.value,
            })
            .collect(),
    })?)
}
