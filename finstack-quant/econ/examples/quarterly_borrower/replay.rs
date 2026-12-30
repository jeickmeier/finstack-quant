//! Replay Juniper's base-case free cash flow forecasts in decision order.
//!
//! Index quarters by `4 * year + quarter - 1` and days from 1970-01-01.
//! A release belongs to a snapshot when its publication day is at or before
//! the cutoff. Prior forecasts stay frozen even when a later decision sees
//! revised filings. The scoring date is independent of every forecast cutoff.
//!
//! The dynamic path starts after the last filing, so it can include quarters
//! before the scheduled target. Cash flow remains in USD through scoring.
//! See Hyndman and Athanasopoulos on [rolling forecast origins](https://otexts.com/fpptr/tscv.html)
//! and Angelini et al. on [monthly bridge equations](https://www.ecb.europa.eu/pub/pdf/scpwps/ecbwp949.pdf).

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

/// Propagate fixture, calendar and estimation errors to the example driver.
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Rows = Vec<(i32, Vec<f64>)>;

/// Entity key shared by filings, guidance and the scoring schedule.
pub const ISSUER: &str = "Juniper Packaging";
/// Fiscal-quarter index of the 2025 fourth-quarter cash flow target.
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

/// A scheduled review with one information cutoff shared by all horizons.
#[derive(Clone, Deserialize)]
pub struct Decision {
    /// ISO decision date used to build the schedule key for each horizon.
    pub id: String,
    /// Reference fiscal quarter, which may still lack a published filing.
    pub origin: i32,
    /// Day of the review measured from 1970-01-01.
    pub decision: i32,
    /// Last eligible publication day, one day before this fixture's review.
    pub cutoff: i32,
    /// Within-quarter review stage used to match past combination errors.
    pub slot: String,
    /// Target offsets in quarters from `origin`. Zero targets the origin itself.
    pub horizons: Vec<i32>,
    /// Previous review's cutoff for nowcast revisions, absent at the first
    /// review of an origin quarter.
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

/// Synthetic releases and forecasting rules spanning the whole replay.
/// Access the release histories through an as-of snapshot when forecasting.
#[derive(Clone, Deserialize)]
pub struct Fixture {
    calendar: Vec<FiscalPeriod>,
    /// Reviews in chronological order, including repeated origins.
    pub decisions: Vec<Decision>,
    targets: Vec<Target>,
    models: Vec<String>,
    combinations: Vec<NamedCombination>,
    scenarios: Vec<Scenario>,
    /// Seed, path count and draw retention for the full schedule.
    pub simulation: SimulationSpec,
    max_lags: usize,
    /// Dated management and external estimates, including later updates.
    pub guidance: Vec<Release>,
    nowcast: Bridge,
    /// Macro observations and issuer accounts with release IDs and revisions.
    pub releases: Vec<Release>,
}

impl Fixture {
    /// Decode the embedded quarterly borrower JSON.
    ///
    /// # Returns
    ///
    /// All reviews, including those omitted by the short command-line run.
    ///
    /// # Errors
    ///
    /// Returns a decoding error for malformed records or missing required fields.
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
    /// Index fiscal closes and prepare separate selectors for each release source.
    ///
    /// # Arguments
    ///
    /// * `fixture` - Complete archive including the fiscal calendar and FCF model
    ///   orders. The archive takes ownership of all vintages.
    ///
    /// # Returns
    ///
    /// A replay archive with an empty snapshot cache. The first read at each
    /// cutoff selects the then-visible versions.
    ///
    /// # Errors
    ///
    /// Fails if the calendar is empty or the FCF target is missing.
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

/// Forecast inputs and fitted models frozen at one decision cutoff.
pub struct Review {
    /// Complete observed macro quarters in the driver's column order.
    pub history: Rows,
    /// Visible filing levels in USD, sorted by fiscal-quarter index.
    pub filed: Vec<(i32, f64)>,
    /// Conditional VAR paths starting with pending macro quarters.
    pub outlook: ConditionalVarFit,
    /// Borrower ARDL estimated on the visible cash flow and driver histories.
    pub fit: ArdlFit,
    /// Last fiscal quarter required by the longest requested horizon.
    pub end: i32,
}

/// Estimate the pending macro quarters, project the drivers and fit the borrower equation.
///
/// The bridge supplies both a mean and a covariance for the conditional VAR.
/// See Waggoner and Zha on [conditional forecasts in dynamic systems](https://fraser.stlouisfed.org/title/working-papers-federal-reserve-bank-atlanta-8586/conditional-forecasts-dynamic-multivariate-models-656664/fulltext).
///
/// # Arguments
///
/// * `archive` - Mutable release archive that caches the snapshot for this cutoff.
/// * `day` - Review supplying the inclusive cutoff, origin quarter, previous
///   revision date if available and at least one forecast horizon.
///
/// # Returns
///
/// The visible histories, scenario paths and fitted cash flow equation through
/// the requested data vintage. Pass a path from the outlook to `project`.
///
/// # Errors
///
/// Fails on missing calendar or history, an incomplete nowcast, missing joint
/// covariance, or an invalid or unidentifiable VAR or borrower equation.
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

/// One projected quarter with its simulated central 80% range in USD.
/// Any failed replication for the quarter suppresses all three percentiles.
pub struct Step {
    /// Fiscal-quarter index, including any unfiled quarter before the target.
    pub period: i32,
    /// Recursive point forecast at the supplied driver means.
    pub mean: f64,
    /// Simulated lower endpoint at probability 0.10.
    pub p10: Option<f64>,
    /// Simulated median, which may differ from the point forecast.
    pub p50: Option<f64>,
    /// Simulated upper endpoint at probability 0.90.
    pub p90: Option<f64>,
}

/// Project the borrower along one driver path.
///
/// The [fixed-length block bootstrap](https://stat.ethz.ch/R-manual/R-devel/library/boot/html/tsboot.html)
/// uses aligned histories. Simulated levels follow the
/// [type 7 quantile convention](https://stat.ethz.ch/R-manual/R-devel/library/stats/html/quantile.html).
///
/// # Arguments
///
/// * `review` - Frozen driver history, filed cash flows and ARDL for this vintage.
/// * `path` - Macro scenario with matching drivers and coverage to the last target.
/// * `simulation` - Seed and at least two joint replications. The returned steps
///   retain only summaries, even when the simulation retains individual draws.
///
/// # Returns
///
/// One step per quarter from the first unfiled period through `review.end`,
/// in chronological order. An unavailable simulated range preserves the point.
///
/// # Errors
///
/// Propagates inconsistent driver or filing histories, invalid simulation
/// settings and insufficient residual history for a four-quarter block.
///
/// # Panics
///
/// Asserts that the analytical and simulated paths cover the same number of steps.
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

/// Append-only schedule and record of every forecast attempt, including failures.
#[derive(Clone, Default)]
pub struct Book {
    /// One target per decision and horizon, in processing order.
    pub schedule: Vec<ForecastSchedule>,
    /// Model and combination attempts keyed by schedule ID and model name.
    /// Count issued points by present `value`. Missing values retain a reason.
    pub forecasts: Vec<ForecastPoint>,
}

/// Issue every forecast at each decision, using only releases visible at its cutoff.
///
/// # Arguments
///
/// * `archive` - Caches the current snapshot and historical snapshots needed to
///   align the direct quantile regressors at the same offset from quarter close.
/// * `decisions` - New reviews in chronological order, with unique IDs and
///   horizons covered by the fixture calendar.
/// * `simulation` - Joint path settings for the dynamic model at every review.
/// * `book` - Prior schedule and attempts, consumed and extended in order.
///   Start with an empty book. Combination weights use earlier reviews in the
///   same slot and horizon, with outcomes visible at the current cutoff.
///
/// # Returns
///
/// The extended book. Model estimation failures, missing guidance and
/// unavailable combinations keep a missing point with a reason. A crossed
/// quantile fit can still contribute its median without the outer quantiles.
///
/// # Errors
///
/// Propagates archive, calendar and combination errors. Missing base filings,
/// unknown model names and duplicate quantile requests abort the replay.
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
///
/// # Arguments
///
/// * `archive` - Supplies every Juniper FCF revision for outcome selection.
/// * `book` - Frozen schedule and attempts. Scoring leaves earlier forecasts intact.
/// * `models` - At least two distinct model keys in the desired comparison order.
/// * `policy` - Choose the first print or the latest revision visible through
///   the inclusive scoring day `AS_OF`.
///
/// # Returns
///
/// Absolute-loss comparisons in USD on matched rows, plus attempt counts
/// and row-level reasons for excluding candidates. No bootstrap is requested.
///
/// # Errors
///
/// Returns the evaluator's validation error for an invalid model list,
/// inconsistent dates, duplicate keys or malformed forecasts and outcomes.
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
