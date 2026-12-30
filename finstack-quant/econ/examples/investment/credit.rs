//! A borrower remains under observation when one of its facilities exits.
//!
//! Freeze the last verified grade and opening exposure before projecting.
//! Default is shared across the borrower and loan paths. Refinancing and
//! prepayment compete conditional on survival. See the Bank of England's
//! [ordered rating model](https://www.bankofengland.co.uk/working-paper/2001/stability-of-ratings-transitions)
//! and the R survival package's [competing risks guide](https://stat.ethz.ch/R-manual/R-devel/library/survival/doc/compete.pdf).

use super::{
    BTreeMap, FCF_UNIT, FIRST, Issuer, JUNIPER, Loan, REVIEW, Result, Study, Trace, econ, json,
    number,
};
use econ::{ExitCause, RiskPopulation, SurvivalHistory, SurvivalQuarter};

const ORIGIN: i32 = REVIEW - 1; // Last verified close, 2025 Q2
const END: i32 = ORIGIN + 4;
const TERM: u32 = 16;
const CAUSES: [(ExitCause, &str); 4] = [
    (ExitCause::Default, "default"),
    (ExitCause::Maturity, "maturity"),
    (ExitCause::Refinancing, "refinancing"),
    (ExitCause::Prepayment, "prepayment"),
];

struct Opening<'a> {
    issuer: &'a Issuer,
    grade: usize,
    loan: &'a Loan,
}

// Opening confirmation is distinct from observing the interval's eventual close.
// In particular, BoxCo's July replacement is known but its future exit is not.
fn opening(issuer: &Issuer, cutoff: i32) -> Result<Opening<'_>> {
    if issuer
        .grades
        .iter()
        .any(|r| r.available <= cutoff && r.grade == 3)
    {
        return Err("already defaulted".into());
    }
    let grade = issuer
        .grades
        .iter()
        .find(|r| r.period == ORIGIN && r.available <= cutoff && r.observed <= cutoff)
        .ok_or("unverified Q2 status")?
        .grade;
    let exposure = issuer
        .grades
        .iter()
        .find(|r| r.period == REVIEW && r.confirmed <= cutoff)
        .ok_or("unconfirmed opening exposure")?;
    let loan = issuer
        .loans
        .iter()
        .find(|l| l.opened <= cutoff && l.start == exposure.facility)
        .ok_or("unreported loan opening")?;
    if loan.reported <= cutoff {
        return Err("loan already closed or observation ended".into());
    }
    Ok(Opening {
        issuer,
        grade,
        loan,
    })
}

// Only first releases known at each historical opening enter credit training.
// Each predictor for interval q is the first print for q-2 in USD 10 million.
fn cash_flows(spec: &super::forecast::StudyArchive, cutoff: i32) -> BTreeMap<(&str, i32), f64> {
    let ends: BTreeMap<_, _> = spec
        .calendar
        .iter()
        .map(|q| (q.period, q.period_end))
        .collect();
    let mut first = BTreeMap::new();
    for r in spec
        .releases
        .iter()
        .filter(|r| r.name == "fcf" && r.available <= cutoff)
    {
        if r.available > ends[&(r.period + 1)] {
            continue;
        }
        let earliest = first.entry((r.entity.as_str(), r.period)).or_insert(r);
        if r.available < earliest.available {
            *earliest = r;
        }
    }
    first
        .into_iter()
        .map(|(key, r)| (key, r.value / FCF_UNIT))
        .collect()
}

struct Models {
    borrower: econ::CompetingRisksFit,
    facility: econ::CompetingRisksFit,
    grades: econ::MigrationFit,
}

fn train(
    data: &Study,
    cutoff: i32,
    cash: &BTreeMap<(&str, i32), f64>,
    trace: &mut Trace,
) -> Result<Models> {
    let names = vec!["fcf_10m".to_string()];
    let mut borrowers = Vec::new();
    let mut facilities = Vec::new();
    let mut rows = Vec::new();
    for issuer in &data.issuers {
        if issuer.name == "Spruce" {
            continue; // external issuer holdout
        }
        let mut source = Vec::new();
        let mut start = issuer.initial_grade;
        for r in issuer
            .grades
            .iter()
            .take_while(|r| r.available <= cutoff && r.observed <= cutoff && r.period <= ORIGIN)
        {
            let period = r.period;
            let x = vec![
                *cash
                    .get(&(issuer.name.as_str(), period - 2))
                    .ok_or("missing FCF at historical opening")?,
            ];
            rows.push(econ::MigrationRow {
                issuer: issuer.name.clone(),
                origin: period - 1,
                start,
                x: x.clone(),
                end: Some(r.grade),
                available: Some(period),
            });
            source.push(SurvivalQuarter {
                period,
                available: period,
                known: period - 1,
                x,
                event: (r.grade == 3).then_some(ExitCause::Default),
            });
            start = r.grade;
        }
        if source.is_empty() {
            continue;
        }
        for loan in issuer
            .loans
            .iter()
            .filter(|l| l.opened <= cutoff && l.start <= ORIGIN)
        {
            // Refinance and prepay are conditional on survival before term.
            // Keep the complete prior spell even when its final quarter drops.
            let from = usize::try_from(loan.start - FIRST)?;
            let mut quarters = Vec::new();
            for (q, r) in source.iter().zip(&issuer.grades).skip(from) {
                if r.confirmed > cutoff
                    || r.facility != loan.start
                    || q.event.is_some()
                    || q.period - loan.start + 1 >= i32::try_from(TERM)?
                {
                    break;
                }
                let mut interval = q.clone();
                if loan.reported <= cutoff && loan.end == q.period {
                    interval.event = loan.event;
                }
                quarters.push(interval);
            }
            if !quarters.is_empty() {
                facilities.push(SurvivalHistory {
                    issuer: issuer.name.clone(),
                    facility: Some(format!("loan-{}", loan.start)),
                    entry: 1,
                    quarters,
                });
            }
        }
        borrowers.push(SurvivalHistory {
            issuer: issuer.name.clone(),
            facility: None,
            entry: 1,
            quarters: source,
        });
    }
    let mut estimate = |id: &str, population, causes, histories| -> Result<_> {
        let sample = econ::SurvivalSpec {
            population,
            causes,
            as_of: ORIGIN,
            histories,
        };
        let baseline = study!(trace, survival, id, &sample);
        eprintln!("{} {population:?} histories at age 1", baseline.at_risk[0]);
        Ok(study!(
            trace,
            competing_risks,
            id,
            econ::CompetingRisksSpec {
                sample,
                names: names.clone(),
                duration: true,
                maturity_age: None,
                ridge: 0.1,
            }
        ))
    };
    let borrower = estimate(
        "train/borrower",
        RiskPopulation::Borrower,
        vec![ExitCause::Default],
        borrowers,
    )?;
    let facility = estimate(
        "train/facility",
        RiskPopulation::Facility,
        vec![ExitCause::Refinancing, ExitCause::Prepayment],
        facilities,
    )?;
    let grades = study!(
        trace,
        migration,
        "train/grades",
        econ::MigrationSpec {
            grades: ["IG", "BB", "B"].map(String::from).to_vec(),
            names,
            as_of: ORIGIN,
            ridge: 0.1,
            rows,
        }
    );
    Ok(Models {
        borrower,
        facility,
        grades,
    })
}

struct Frozen<'a> {
    opening: Opening<'a>,
    grades: Vec<f64>,
    incidence: Vec<f64>,
}

fn project(
    opening: &Opening<'_>,
    scenario: &str,
    x: Vec<Vec<f64>>,
    models: &Models,
    trace: &mut Trace,
) -> Result<(Vec<f64>, Vec<f64>)> {
    let name = &opening.issuer.name;
    let prefix = format!("{name}/{scenario}");
    let loan = format!("loan-{}", opening.loan.start);
    let mut path = |fit: &econ::CompetingRisksFit, key: &str, first: i32| -> Result<_> {
        Ok(study!(
            trace,
            predict_survival,
            format!("{prefix}/{key}"),
            econ::PredictSurvivalSpec {
                names: fit.names.clone(),
                scenario: scenario.into(),
                fit: fit.clone(),
                x: x.clone(),
                entry: u32::try_from(REVIEW + 1 - first)?,
            }
        ))
    };
    let default_risk = path(&models.borrower, "borrower", FIRST)?;
    let conditional = path(&models.facility, &loan, opening.loan.start)?;
    let joint = study!(
        trace,
        facility_path,
        format!("{prefix}/{loan}"),
        econ::FacilityPathSpec {
            issuer: name.clone(),
            owner: name.clone(),
            facility: loan,
            start: opening.loan.start,
            entry: u32::try_from(REVIEW + 1 - opening.loan.start)?,
            maturity_age: TERM,
            borrower: default_risk.clone(),
            conditional,
        }
    );
    let rating = study!(
        trace,
        predict_migration,
        format!("{prefix}/grades"),
        econ::PredictMigrationSpec {
            fit: models.grades.clone(),
            names: models.grades.names.clone(),
            x,
            scenario: scenario.into(),
            default_risk: default_risk.clone(),
        }
    );
    assert_eq!(joint.causes, CAUSES.map(|(c, _)| c));
    for (i, point) in joint.curve.iter().enumerate() {
        let pd = default_risk.curve[i].incidence[0];
        let grades = &rating.transitions[i][opening.grade];
        assert!((grades[3] - pd).abs() < 1e-12);
        assert!((grades.iter().sum::<f64>() - 1.).abs() < 1e-12);
        assert!((point.survival + point.incidence.iter().sum::<f64>() - 1.).abs() < 1e-12);
        assert!(point.incidence[0] <= pd + 1e-12);
        if i == 0 {
            assert!((point.incidence[0] - pd).abs() < 1e-12);
        } else {
            let prev = &joint.curve[i - 1];
            assert!(
                point
                    .incidence
                    .iter()
                    .zip(&prev.incidence)
                    .all(|(a, b)| a >= b)
            );
            if prev.survival == 0. {
                assert_eq!(point.incidence, prev.incidence);
            }
        }
        if name == JUNIPER && matches!(i + 1, 1 | 4 | 9 | 12) {
            eprintln!(
                "{prefix}, conditional on Q2 survivor and Q3 opening exposure, {ORIGIN} → {REVIEW}…{} [IG, BB, B, default] {grades:.6?}, loan refinancing {:.6}",
                ORIGIN + i32::try_from(i + 1)?,
                point.incidence[2]
            );
        }
    }
    Ok((
        rating.transitions[3][opening.grade].clone(),
        joint.curve[3].incidence.clone(),
    ))
}

/// Project the credit cohort at the September review before scoring outcomes.
///
/// # Arguments
///
/// * `data` - Credit histories with dated grade observations and loan events.
/// * `spec` - Focused archive whose first decision supplies the inclusive cutoff.
/// * `run` - Frozen issuer cash flow forecasts by scenario and quarter.
/// * `trace` - Optional trace of estimation, projection and scoring calls.
///
/// # Returns
///
/// Prints exclusions and selected projections, appending calls when tracing.
///
/// # Errors
///
/// Propagates failed required fits, missing projected exposures and invalid
/// loan, rating or evaluation paths.
pub(super) fn run(
    data: &Study,
    spec: &super::forecast::StudyArchive,
    run: &super::forecast::ForecastRun,
    trace: &mut Trace,
) -> Result<()> {
    let cutoff = spec.decisions[0].cutoff;
    let cash = cash_flows(spec, cutoff);
    let models = train(data, cutoff, &cash, trace)?;
    let mut cohort = Vec::new();
    for issuer in &data.issuers {
        match opening(issuer, cutoff) {
            Ok(o) => cohort.push(o),
            Err(reason) => eprintln!("Excluded {} at {ORIGIN}: {reason}", issuer.name),
        }
    }
    let expanded_issuers: Vec<String> = cohort
        .iter()
        .filter(|o| !spec.issuers.contains(&o.issuer.name))
        .map(|o| o.issuer.name.clone())
        .collect();
    let additional = if expanded_issuers.is_empty() {
        None
    } else {
        Some(super::forecast::run(
            spec,
            &expanded_issuers,
            &[0, 1],
            true,
            &["dynamic"],
            trace,
            None,
        )?)
    };
    let paths: BTreeMap<_, _> = run
        .rows
        .iter()
        .chain(additional.iter().flat_map(|r| &r.rows))
        .filter(|r| r.point.model == "dynamic")
        .map(|r| {
            (
                (r.issuer.as_str(), r.scenario.as_str(), r.horizon),
                r.point.value,
            )
        })
        .collect();
    let mut frozen = Vec::new();
    for open in cohort {
        let issuer = open.issuer.name.as_str();
        let quarters = if issuer == JUNIPER { 12 } else { 4 };
        let mut base = None;
        for scenario in ["base", "downside"] {
            let mut x = Vec::new();
            for step in 0..quarters {
                let value = if step < 2 {
                    cash.get(&(issuer, REVIEW - 2 + i32::try_from(step)?))
                        .copied()
                } else {
                    paths
                        .get(&(issuer, scenario, step - 2))
                        .copied()
                        .flatten()
                        .map(|v| v / FCF_UNIT)
                };
                x.push(vec![value.ok_or("missing lagged FCF exposure")?]);
            }
            let result = project(&open, scenario, x, &models, trace)?;
            if scenario == "base" {
                base = Some(result);
            }
        }
        let (grades, incidence) = base.ok_or("missing base path")?;
        frozen.push(Frozen {
            opening: open,
            grades,
            incidence,
        });
    }
    let n = frozen.partition_point(|r| spec.issuers.contains(&r.opening.issuer.name));
    let score_day = spec
        .calendar
        .iter()
        .find(|q| q.period == END)
        .ok_or("missing credit scoring date")?
        .period_end;
    score("peers", spec.issuers.len(), &frozen[..n], score_day, trace)?;
    if additional.is_some() {
        score("expanded", data.issuers.len(), &frozen, score_day, trace)?;
    }
    Ok(())
}

fn score(
    label: &str,
    population: usize,
    frozen: &[Frozen<'_>],
    score_day: i32,
    trace: &mut Trace,
) -> Result<()> {
    // Only now attach actuals. A first exit resolves a loan, even if the
    // borrower later defaults after refinancing. Pulp is censored after Q4.
    let mut moves = econ::EvaluateMigrationSpec {
        grades: ["IG", "BB", "B"].map(String::from).to_vec(),
        horizon: 4,
        as_of: END,
        rows: Vec::new(),
    };
    let mut defaults = Vec::new();
    let mut loans = Vec::new();
    let mut pending = 0;
    for f in frozen {
        let issuer = f.opening.issuer;
        let last = issuer
            .grades
            .iter()
            .rfind(|r| r.period <= END)
            .ok_or("missing credit follow-up")?;
        let visible = last.observed <= score_day && last.available <= score_day;
        pending += usize::from(!visible);
        let event = visible && last.grade == 3;
        let end = (event || (visible && last.period == END)).then_some(last.grade);
        let row = econ::SurvivalForecast {
            issuer: issuer.name.clone(),
            facility: None,
            origin: ORIGIN,
            trained_through: ORIGIN,
            probability: f.grades[3],
            observed: u32::try_from(last.period - ORIGIN)?,
            event: event.then_some(ExitCause::Default),
            available: if visible { last.period } else { END + 1 },
        };
        let loan = f.opening.loan;
        loans.push(econ::SurvivalForecast {
            facility: Some(format!("loan-{}", loan.start)),
            observed: u32::try_from(loan.end.min(END) - ORIGIN)?,
            event: loan
                .event
                .filter(|_| loan.reported <= score_day && loan.end <= END),
            available: if loan.end <= END && loan.reported > score_day {
                END + 1
            } else {
                loan.end.min(END)
            },
            ..row.clone()
        });
        defaults.push(row);
        moves.rows.push(econ::MigrationOutcome {
            issuer: issuer.name.clone(),
            origin: ORIGIN,
            start: f.opening.grade,
            probabilities: f.grades.clone(),
            end,
            available: end.map(|_| END),
        });
    }
    let coverage = |key: &str, censored: usize, pending: usize, scored: usize, brier| {
        eprintln!(
            "{label}/{key} base, {ORIGIN} survivor and {REVIEW} opening → {END} (4Q), eligible {}, excluded {}, forecast {}, censored {censored}, pending {pending}, scored {scored}, Brier {}",
            frozen.len(),
            population - frozen.len(),
            frozen.len(),
            number(brier)
        );
    };
    let rating = study!(trace, evaluate_migration, format!("{label}/grades"), moves);
    coverage(
        "grades",
        rating.unavailable - pending,
        pending,
        rating.scored_rows.len(),
        rating.brier,
    );
    let mut assess = |key: &str, population, cause, rows| -> Result<()> {
        let risk = study!(
            trace,
            evaluate_survival,
            format!("{label}/{key}"),
            econ::EvaluateSurvivalSpec {
                population,
                cause,
                horizon: 4,
                as_of: END,
                rows,
            }
        );
        coverage(
            key,
            risk.censored,
            risk.pending,
            risk.count - risk.censored,
            risk.brier,
        );
        Ok(())
    };
    assess(
        "borrower",
        RiskPopulation::Borrower,
        ExitCause::Default,
        defaults,
    )?;
    for (j, (cause, key)) in CAUSES.into_iter().enumerate() {
        for (row, f) in loans.iter_mut().zip(frozen) {
            row.probability = f.incidence[j];
        }
        assess(
            &format!("facility/{key}"),
            RiskPopulation::Facility,
            cause,
            loans.clone(),
        )?;
    }
    Ok(())
}

/// Check which BoxCo refinancing records qualify at the September cutoff.
///
/// # Arguments
///
/// * `issuer` - Mutable BoxCo fixture. The check changes the Q2 grade release
///   and July loan confirmation in place.
/// * `cutoff` - Last eligible day from 1970-01-01.
///
/// # Returns
///
/// Completes after checking both sides of the cutoff.
///
/// # Errors
///
/// Propagates a missing opening exposure when both records should be visible.
///
/// # Panics
///
/// Asserts the fixture identity, expected loan start and exclusion of late records.
pub(super) fn check_opening(issuer: &mut Issuer, cutoff: i32) -> Result<()> {
    let i = usize::try_from(REVIEW - FIRST)?;
    assert_eq!(issuer.name, "BoxCo");
    issuer.grades[i - 1].available = cutoff + 1;
    assert!(opening(issuer, cutoff).is_err());
    issuer.grades[i - 1].available = cutoff;
    issuer.grades[i].confirmed = cutoff;
    assert_eq!(opening(issuer, cutoff)?.loan.start, REVIEW);
    issuer.grades[i].confirmed += 1;
    assert!(opening(issuer, cutoff).is_err());
    Ok(())
}
