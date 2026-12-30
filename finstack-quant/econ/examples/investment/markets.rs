//! Estimate issuer selection separately from rotation between asset classes.
//!
//! A cash flow forecast gap ranks issuers. A Bayesian VAR ranks markets.
//! Both signals use releases available at the decision cutoff. Later total
//! returns enter the evaluation panel with their own availability dates.

use super::{
    BTreeMap, FCF_UNIT, FIRST, LISTED, Month, REVIEW, Result, Study, Trace, econ, json, number,
};
use econ::{EvaluateSignalsSpec, FactorAggregation, FactorRelease, FactorSeries, SignalRelease};

const ASSETS: [&str; 5] = [
    "treasury",
    "investment_grade",
    "high_yield",
    "equity",
    "cash",
];
const LAST: i32 = 2027 * 12 - 1;

fn release_month(market: &[Month], day: i32) -> i32 {
    market
        .get(market.partition_point(|m| m.end < day))
        .map_or(LAST + 1, |m| m.period)
}

fn realized(name: &str, period: i32, available: i32, value: f64) -> econ::ReturnRelease {
    econ::ReturnRelease {
        entity: name.into(),
        period,
        available,
        value: Some(value),
    }
}

fn panel(market: &[Month], benchmark: &str, names: &[&str]) -> EvaluateSignalsSpec {
    let mut returns = Vec::new();
    for m in market.iter().filter(|m| m.period >= LISTED) {
        for (name, value) in ASSETS.into_iter().zip(m.returns) {
            returns.push(realized(
                name,
                m.period,
                release_month(market, m.available),
                value,
            ));
        }
    }
    EvaluateSignalsSpec {
        signal: names[0].into(),
        names: names.iter().map(|s| (*s).to_string()).collect(),
        signals: Vec::new(),
        exits: Vec::new(),
        returns,
        benchmark: benchmark.into(),
        cash: "cash".into(),
        as_of: LAST,
        horizons: vec![1, 3, 6, 12],
        delays: vec![0],
        quantiles: 3,
        level: 0.95,
    }
}

fn report(fit: &econ::EvaluateSignalsFit) {
    for h in &fit.horizons {
        let group = &h.study.delays[0];
        eprintln!(
            "{} vs {} over {}m, {} dates, rank IC {}, top minus bottom {}, slope {}",
            h.study.spec.signal,
            fit.benchmark,
            h.horizon,
            group.rank_ic.n_dates,
            number(group.rank_ic.mean),
            number(group.spread.mean),
            number(h.premia.delays[0].coefficients[1].mean)
        );
    }
}

/// Rank bonds and equities using the gap between dynamic and seasonal FCF.
///
/// # Arguments
///
/// * `data` - Security histories, listings, terminal events and benchmarks.
/// * `decisions` - Review dates and inclusive publication cutoffs.
/// * `run` - Base-case forecasts one quarter ahead, keyed by issuer and model.
/// * `trace` - Optional output for the bond and equity evaluation calls.
///
/// # Returns
///
/// Reports each signal against its own benchmark and records the requested calls.
///
/// # Errors
///
/// Propagates inconsistent panel inputs or failed signal evaluation.
pub(super) fn selection(
    data: &Study,
    decisions: &[super::forecast::Decision],
    run: &super::forecast::ForecastRun,
    trace: &mut Trace,
) -> Result<()> {
    // A quarterly score is the as-issued difference from the seasonal
    // forecast for the same target. No revised FCF enters the ranking.
    let mut cash = BTreeMap::new();
    for row in &run.rows {
        let origin = row.period - 1;
        cash.insert(
            (row.issuer.as_str(), origin, row.point.model.as_str()),
            row.point.value,
        );
    }
    let mut bonds = panel(
        &data.market,
        "investment_grade",
        &[
            "fcf_gap",
            "materials",
            "industrial",
            "grade",
            "duration",
            "spread_bp",
            "noise",
        ],
    );
    let mut stocks = panel(
        &data.market,
        "equity",
        &[
            "fcf_gap",
            "materials",
            "industrial",
            "log_size",
            "beta",
            "value",
            "noise",
        ],
    );
    for firm in &data.issuers {
        for d in decisions {
            let Some(member) = firm
                .membership
                .iter()
                .filter(|m| m.available <= d.cutoff)
                .max_by_key(|m| m.available)
            else {
                continue;
            };
            if firm.exit.as_ref().is_some_and(|e| e.available <= d.cutoff) {
                continue;
            }
            let q = d.origin;
            let period = q * 3 + 2;
            let m = firm
                .listed
                .iter()
                .filter(|m| m.available <= d.cutoff)
                .max_by_key(|m| (m.period, m.available))
                .ok_or("missing listing characteristics")?;
            let grade = firm
                .grades
                .iter()
                .filter(|g| g.available <= d.cutoff)
                .max_by_key(|g| (g.period, g.available))
                .ok_or("missing grade")?;
            let value = |model| cash[&(firm.name.as_str(), q, model)];
            let gap = value("dynamic")
                .zip(value("seasonal"))
                .map(|(a, b)| (a - b) / FCF_UNIT);
            let sector = &member.sector;
            let grade = f64::from(u32::try_from(grade.grade)?);
            let signal = |a, b, c| SignalRelease {
                entity: firm.name.clone(),
                period,
                available: period,
                member: true,
                values: vec![
                    gap,
                    Some(f64::from(sector == "Materials")),
                    Some(f64::from(sector == "Industrial")),
                    Some(a),
                    Some(b),
                    Some(c),
                    Some(m.null_signal),
                ],
            };
            bonds
                .signals
                .push(signal(grade, firm.duration, m.spread_bp));
            stocks
                .signals
                .push(signal(firm.log_size, firm.beta, m.value));
        }
        // Terminal events belong to scoring, including any realized between
        // the frozen snapshot and entry. Never infer an exit from missing rows.
        if let Some(exit) = &firm.exit
            && exit.period <= LAST
        {
            for p in [&mut bonds, &mut stocks] {
                p.exits.push(econ::SignalExit {
                    entity: firm.name.clone(),
                    period: exit.period,
                    available: release_month(&data.market, exit.available),
                    kind: exit.kind,
                });
            }
        }
        for m in &firm.listed {
            let available = release_month(&data.market, m.available);
            bonds
                .returns
                .push(realized(&firm.name, m.period, available, m.bond));
            stocks
                .returns
                .push(realized(&firm.name, m.period, available, m.stock));
        }
    }
    for p in [bonds, stocks] {
        let purpose = format!("selection/{}", p.benchmark);
        let fit = study!(trace, evaluate_signals, purpose, p);
        report(&fit);
    }
    Ok(())
}

fn history(market: &[Month], cutoff: i32) -> &[Month] {
    // A VAR needs an uninterrupted history. Stop at the first unpublished close.
    &market[..market
        .iter()
        .take_while(|m| m.end <= cutoff && m.available <= cutoff)
        .count()]
}

/// Check that the August close enters the continuous history on release.
///
/// # Arguments
///
/// * `market` - Mutable monthly series. The August publication date is moved
///   to the cutoff and then to the next day.
/// * `cutoff` - Inclusive publication day measured from 1970-01-01.
///
/// # Returns
///
/// Completes after verifying both eligible history lengths.
///
/// # Errors
///
/// Fails if the fixture lacks the August close.
///
/// # Panics
///
/// Asserts that the date change excludes exactly the last eligible month.
pub(super) fn check_close(market: &mut [Month], cutoff: i32) -> Result<()> {
    let i = market
        .iter()
        .position(|m| m.period == REVIEW * 3 + 1)
        .ok_or("missing August market close")?;
    market[i].available = cutoff;
    assert_eq!(history(market, cutoff).len(), i + 1);
    market[i].available = cutoff + 1;
    assert_eq!(history(market, cutoff).len(), i);
    Ok(())
}

/// Score the same market ranking against cash over four holding periods.
///
/// # Arguments
///
/// * `market` - Monthly return panel with release dates in chronological order.
/// * `decisions` - Reviews defining the known history and next investment month.
/// * `trace` - Optional output for VAR forecasts and the signal evaluation.
///
/// # Returns
///
/// Reports performance of the fixed ranking over each holding period. The
/// forecast depth spans any unreleased closes before the investment month.
///
/// # Errors
///
/// Propagates missing history, invalid forecast depth and failed VAR or
/// evaluation requests.
pub(super) fn rotation(
    market: &[Month],
    decisions: &[super::forecast::Decision],
    trace: &mut Trace,
) -> Result<()> {
    // Rank broad markets by a one-month Bayesian VAR forecast. Compare
    // the same frozen ranking over four holding lengths against cash.
    let mut rotation = panel(market, "cash", &["forecast"]);
    for d in decisions {
        let period = d.origin * 3 + 2;
        let known = history(market, d.cutoff);
        let last = known.last().ok_or("no published market returns")?.period;
        let depth = usize::try_from(period + 1 - last)?;
        let fit = study!(
            trace,
            bvar,
            format!("rotation/{period}"),
            econ::BvarSpec {
                model: econ::VarSpec {
                    names: ASSETS[..4].iter().map(|s| (*s).into()).collect(),
                    lags: 1,
                    intercept: true,
                    horizon: depth
                },
                x: known
                    .iter()
                    .flat_map(|m| m.returns[..4].iter().copied())
                    .collect(),
                own_lag: vec![0.; 4],
                tightness: vec![0.1, 0.2, 0.5],
                decay: 1.,
                scales: None,
                seed: 20261215,
                draws: 199,
                retain_draws: false,
                actuals: None,
            }
        );
        let investable = &fit.forecasts[4 * (depth - 1)..4 * depth];
        for (name, &prediction) in ASSETS[..4].iter().zip(investable) {
            rotation.signals.push(SignalRelease {
                entity: (*name).into(),
                period,
                available: period,
                member: true,
                values: vec![prediction],
            });
        }
    }
    report(&study!(trace, evaluate_signals, "rotation/cash", rotation));
    Ok(())
}

/// Relate market responses to the previous month's filtered volatility state.
///
/// See [Jordà (2005)](https://doi.org/10.1257/0002828053828518) for the
/// horizon-specific local projection estimates. The study reports associations.
///
/// # Arguments
///
/// * `market` - Monthly releases including the pre-2018 regime training sample.
/// * `spec` - Archive containing the September 2025 review and its information cutoff.
/// * `trace` - Optional output for the fitted regime and market response calls.
///
/// # Returns
///
/// Prints the impact response in each volatility regime and the components of
/// the output nowcast revision. The trace also contains later response horizons.
///
/// # Errors
///
/// Propagates a missing review, unsupported series or failed model estimates.
pub(super) fn macro_view(
    market: &[Month],
    spec: &super::forecast::StudyArchive,
    trace: &mut Trace,
) -> Result<()> {
    let month = REVIEW * 3 + 2;
    let cutoff = spec
        .decisions
        .iter()
        .find(|d| d.origin == REVIEW)
        .ok_or("missing review")?
        .cutoff;
    let training = market.partition_point(|r| r.period < FIRST * 3);
    let available = history(market, cutoff);
    // Estimate once on 2010–17. A filtered probability thereafter uses
    // observations only through its date. Local projections lag the state.
    let regime = study!(
        trace,
        regime,
        "macro/volatility",
        econ::RegimeSpec {
            y: available.iter().map(|r| r.returns[3]).collect(),
            names: vec![],
            x: vec![],
            lags: 0,
            train_rows: training,
        }
    );
    let stressed = usize::from(regime.variances[1] > regime.variances[0]);
    let projection = study!(
        trace,
        local_projection,
        "macro/shock",
        econ::LocalProjectionSpec {
            rows: available
                .iter()
                .zip(&regime.filtered)
                .skip(training)
                .map(|(m, p)| econ::ProjectionRow {
                    period: m.period,
                    outcome: m.returns[2] - m.returns[4],
                    shock: m.shock,
                    instrument: None,
                    state: Some(p[stressed] > 0.5),
                    controls: Vec::new(),
                })
                .collect(),
            spec: econ::ProjectionSpec {
                horizons: vec![0, 3, 6, 12],
                lags: 1,
                cumulative: false,
                level: 0.95,
                bandwidth: 2,
                bootstrap: None,
                identification: None
            },
        }
    );
    for r in projection.responses.iter().filter(|r| r.horizon == 0) {
        eprintln!(
            "High-yield excess return for +100 bp surprise in {} volatility was {}",
            if r.state == Some(true) { "high" } else { "low" },
            number(r.effect.map(|b| b * 0.01))
        );
    }
    let mut releases: Vec<_> = spec
        .releases
        .iter()
        .filter(|r| r.entity == "macro" && r.name == "output")
        .map(|r| FactorRelease {
            id: r.id.clone(),
            name: r.name.clone(),
            month: r.period * 3 + 2,
            available: r.available,
            value: r.value.ln_1p(),
        })
        .collect();
    for m in market {
        for (name, lag, value) in [
            ("employment", 7, m.employment),
            ("credit", 15, m.credit),
            ("inflation", 20, m.inflation),
        ] {
            releases.push(FactorRelease {
                id: format!("{name}-{}", m.period),
                month: m.period,
                name: name.into(),
                available: m.end + lag,
                value,
            });
        }
    }
    let mut series: Vec<_> = ["employment", "credit", "inflation"]
        .into_iter()
        .map(|name| FactorSeries {
            name: name.into(),
            aggregation: FactorAggregation::Monthly,
        })
        .collect();
    series.push(FactorSeries {
        name: "output".into(),
        aggregation: FactorAggregation::Growth,
    });
    let news = study!(
        trace,
        news,
        "macro/output",
        econ::NewsSpec {
            previous_cutoff: cutoff - 30,
            nowcast: econ::FactorNowcastSpec {
                model: econ::DynamicFactorSpec {
                    series,
                    releases,
                    first_month: market[0].period,
                    last_month: month,
                    cutoff,
                    factors: 1,
                    max_iterations: 200,
                    tolerance: 1e-4
                },
                target: "output".into(),
                month,
            },
        }
    );
    assert!((news.prior + news.revision + news.news + news.refit - news.current).abs() < 1e-10);
    eprintln!(
        "Output nowcast, log growth {:.5}, released news {:+.5}, revisions {:+.5}, refit {:+.5}",
        news.current, news.news, news.revision, news.refit
    );
    Ok(())
}
