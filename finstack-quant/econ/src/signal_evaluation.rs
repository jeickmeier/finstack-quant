//! Compare dated security selections or asset-class signals against a common
//! benchmark across holding periods. Fama and MacBeth (1973), JPE 81, 607–636.

use crate::{
    FamaMacBethFit, FamaMacBethSpec, HacKernel, ReturnRelease, SignalExclusion, SignalRelease,
    SignalSpec, SignalStudy, check_workspace,
    signals::{
        forward::{end_period, holding_return, prepare},
        study::{groups, summarize_premia, summarize_signal},
    },
};
use finstack_quant_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Terminal event for a traded security. The issuer may continue to trade other instruments.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SignalExitKind {
    /// Default with realized recovery included in the terminal total return.
    Default,
    /// Delisting, including acquisition proceeds if applicable.
    Delisting,
}

/// Exit of a security with proceeds measured by its last return observation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SignalExit {
    /// Security identifier. Use a new identifier following any relisting.
    pub entity: String,
    /// Last period earning a security return, inclusive.
    pub period: i32,
    /// First observable period of the event, at or after the exit.
    pub available: i32,
    /// Economic reason the security ceases trading.
    pub kind: SignalExitKind,
}

/// Frozen signals, tradable universe, benchmark and terminal proceeds on one period grid.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EvaluateSignalsSpec {
    /// Column names for all predictors and controls in the cross-sectional regression.
    pub names: Vec<String>,
    /// Membership and characteristics available at each decision, including revisions.
    pub signals: Vec<SignalRelease>,
    /// Single-period simple decimal total returns for securities, benchmark and cash.
    /// A terminal return must include the value of exit proceeds.
    pub returns: Vec<ReturnRelease>,
    /// At most one terminal event per security. Missing returns never imply an exit.
    #[serde(default)]
    pub exits: Vec<SignalExit>,
    /// Identifier of the common benchmark in returns, for example an index or cash.
    pub benchmark: String,
    /// Identifier of the reinvestment series after an exit. May equal benchmark.
    pub cash: String,
    /// Last inclusive scoring period for returns and events.
    pub as_of: i32,
    /// Exact name in names for correlations and sorted portfolios.
    pub signal: String,
    /// Distinct positive holding lengths, for example 1, 3, 6 and 12 on a monthly grid.
    pub horizons: Vec<usize>,
    /// Distinct waiting periods after each decision before investing. Zero enters immediately.
    pub delays: Vec<usize>,
    /// Count of equally weighted portfolios sorted low to high, at least two.
    pub quantiles: usize,
    /// Pointwise two-sided confidence level strictly between zero and one.
    pub level: f64,
}

/// Security and benchmark returns over exactly the same investment window.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SignalOutcome {
    /// Security identifier from the decision snapshot.
    pub entity: String,
    /// Integer decision period before entry delay.
    pub period: i32,
    /// Number of waiting periods before entry.
    pub delay: usize,
    /// Terminal event known at scoring through the end of this window, if any.
    pub exit: Option<SignalExitKind>,
    /// Security total return in decimals, including cash reinvestment after exit.
    pub total: Option<f64>,
    /// Compounded simple decimal return of the benchmark.
    pub benchmark: Option<f64>,
    /// Total minus benchmark, in decimal units. This can be below −1.
    pub excess: Option<f64>,
    /// Explanation for a missing excess return.
    pub unavailable: Option<String>,
}

/// Signal evidence over one holding period, using all available decisions at that horizon.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SignalHorizon {
    /// Number of periods held after entry.
    pub horizon: usize,
    /// Outcomes by decision, security and requested delay, including unusable rows.
    pub outcomes: Vec<SignalOutcome>,
    /// Correlations and quantile returns based on arithmetic excess returns.
    pub study: SignalStudy,
    /// Intercept and all characteristic slopes on complete excess-return rows.
    pub premia: FamaMacBethFit,
}

/// Signal decay across holding lengths and execution delays.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EvaluateSignalsFit {
    /// Benchmark series used throughout.
    pub benchmark: String,
    /// Cash series used after terminal proceeds are received.
    pub cash: String,
    /// Scoring period used to select returns and exits.
    pub as_of: i32,
    /// Unselected signal releases, common to every horizon.
    pub exclusions: Vec<SignalExclusion>,
    /// Horizon-specific samples and estimates in requested order.
    pub horizons: Vec<SignalHorizon>,
}

impl EvaluateSignalsFit {
    /// Export one row per holding period and entry delay, in requested
    /// horizon order and ascending delay.
    ///
    /// Columns: `horizon` and `delay` (periods), `dates` (decision dates with
    /// a high-minus-low spread), `ic` and `rank_ic` (date-mean correlations),
    /// `bottom` and `top` (date-mean excess return of the lowest and highest
    /// signal quantile), `spread` (date-mean high-minus-low return) and
    /// `spread_p_value` (its two-sided HAC p-value). Returns are decimals per
    /// holding period; absent estimates are null.
    ///
    /// # Errors
    ///
    /// Returns a table validation error if the export schema is invalid.
    pub fn to_table(&self) -> Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        let rows: Vec<_> = self
            .horizons
            .iter()
            .flat_map(|horizon| {
                horizon
                    .study
                    .delays
                    .iter()
                    .map(move |delay| (horizon.horizon, delay))
            })
            .collect();
        let int =
            |name: &str, values: Vec<i64>| TableColumn::new(name, TableColumnData::Int64(values));
        let float = |name: &str, values: Vec<Option<f64>>| {
            TableColumn::new(name, TableColumnData::NullableFloat64(values))
        };
        let quantile = |delay: &crate::signals::SignalDelay, top: bool| {
            let pick = if top {
                delay.quantiles.last()
            } else {
                delay.quantiles.first()
            };
            pick.and_then(|mean| mean.mean)
        };
        TableEnvelope::new(
            vec![
                int("horizon", rows.iter().map(|(h, _)| *h as i64).collect()),
                int("delay", rows.iter().map(|(_, d)| d.delay as i64).collect()),
                int(
                    "dates",
                    rows.iter().map(|(_, d)| d.spread.n_dates as i64).collect(),
                ),
                float("ic", rows.iter().map(|(_, d)| d.ic.mean).collect()),
                float(
                    "rank_ic",
                    rows.iter().map(|(_, d)| d.rank_ic.mean).collect(),
                ),
                float(
                    "bottom",
                    rows.iter().map(|(_, d)| quantile(d, false)).collect(),
                ),
                float("top", rows.iter().map(|(_, d)| quantile(d, true)).collect()),
                float("spread", rows.iter().map(|(_, d)| d.spread.mean).collect()),
                float(
                    "spread_p_value",
                    rows.iter().map(|(_, d)| d.spread.p_value).collect(),
                ),
            ],
            Default::default(),
        )
    }
}

fn validate(spec: &EvaluateSignalsSpec) -> Result<BTreeMap<&str, &SignalExit>> {
    if spec.benchmark.trim().is_empty()
        || spec.cash.trim().is_empty()
        || spec.horizons.is_empty()
        || spec.horizons.contains(&0)
        || spec.horizons.iter().collect::<BTreeSet<_>>().len() != spec.horizons.len()
    {
        return Err(Error::Validation(
            "Supply benchmark and cash labels and distinct positive holding lengths".into(),
        ));
    }
    let windows = spec.signals.len().saturating_mul(spec.delays.len());
    let total = spec
        .horizons
        .iter()
        .fold(0usize, |n, &h| n.saturating_add(h));
    if windows.saturating_mul(total) > 1_000_000_000 {
        return Err(Error::Validation(
            "Signal evaluation work limit exceeded".into(),
        ));
    }
    let k = spec.names.len().saturating_add(1);
    let labels = spec
        .signals
        .iter()
        .fold(0usize, |n, s| n.saturating_add(s.entity.len()));
    let per_window = 64usize
        .saturating_add(24usize.saturating_mul(spec.quantiles))
        .saturating_add(24usize.saturating_mul(k))
        .saturating_add(k.saturating_mul(k));
    check_workspace(
        windows
            .saturating_mul(per_window)
            .saturating_add(labels.saturating_mul(spec.delays.len()).div_ceil(8))
            .saturating_mul(spec.horizons.len())
            .saturating_add(spec.exits.len().saturating_mul(8)),
    )?;
    let mut exits = BTreeMap::new();
    for exit in &spec.exits {
        if exit.entity.trim().is_empty()
            || exit.entity == spec.benchmark
            || exit.entity == spec.cash
            || exit.available < exit.period
            || exits.insert(exit.entity.as_str(), exit).is_some()
        {
            return Err(Error::Validation(
                "Exits require unique securities distinct from benchmark and cash and publication at or after exit".into(),
            ));
        }
    }
    exits.retain(|_, e| e.available <= spec.as_of);
    Ok(exits)
}

/// Evaluate security selection or asset-class rotation against a common benchmark.
///
/// Freeze membership and characteristics at each decision. Subtract compounded
/// benchmark returns from compounded security returns, reinvesting proceeds in
/// cash after a default or delisting. Absent terminal returns leave positions
/// unresolved. Sort before seeing outcomes. Ties use midranks and incomplete
/// portfolios have no reported return. Each horizon uses its own matched dates
/// and Parzen HAC with a Student approximation. Inference requires 16
/// disjoint holding windows and six effective date blocks per statistic.
///
/// # Arguments
///
/// * `spec` - Signal snapshots, holding lengths and entry delays in integer periods,
///   benchmark and cash identifiers, decimal returns, terminal events, inclusive
///   scoring cutoff, regression controls, portfolio count and confidence level.
///
/// # Errors
///
/// Rejects duplicate releases, invalid labels, malformed returns, inconsistent
/// exit dates, invalid settings, excessive work and nonfinite calculations.
pub fn evaluate_signals(spec: &EvaluateSignalsSpec) -> Result<EvaluateSignalsFit> {
    let exits = validate(spec)?;
    let (mut panel, history) = prepare(
        &spec.names,
        &spec.signals,
        &spec.returns,
        &spec.delays,
        spec.as_of,
        spec.horizons[0],
    )?;
    let mut horizons = Vec::with_capacity(spec.horizons.len());
    for &horizon in &spec.horizons {
        panel.horizon = horizon;
        let mut outcomes = Vec::with_capacity(panel.rows.len());
        let mut windows = BTreeMap::new();
        for row in &mut panel.rows {
            let end = end_period(row.period, row.delay, horizon)?;
            let exit = exits.get(row.entity.as_str()).filter(|x| x.period <= end);
            let (total, unavailable) = holding_return(
                &history,
                &row.entity,
                row.period,
                row.delay,
                horizon,
                spec.as_of,
                exit.map(|e| (e.period, spec.cash.as_str())),
            )?;
            let benchmark = match windows.entry((row.period, row.delay)) {
                std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                std::collections::btree_map::Entry::Vacant(entry) => entry.insert(holding_return(
                    &history,
                    &spec.benchmark,
                    row.period,
                    row.delay,
                    horizon,
                    spec.as_of,
                    None,
                )?),
            };
            row.outcome = total.zip(benchmark.0).map(|(r, b)| r - b);
            row.unavailable = unavailable;
            if row.unavailable.is_none()
                && let Some(reason) = &benchmark.1
            {
                row.unavailable = Some(format!("Benchmark unavailable. {reason}"));
            }
            outcomes.push(SignalOutcome {
                entity: row.entity.clone(),
                period: row.period,
                delay: row.delay,
                exit: exit.map(|e| e.kind),
                total,
                benchmark: benchmark.0,
                excess: row.outcome,
                unavailable: row.unavailable.clone(),
            });
        }
        // Preserve the full decision calendar across delays. A longer taper
        // than h-1 keeps overlapping returns near the centre of the kernel.
        let n_dates = windows.len() / spec.delays.len();
        let width = (4 * horizon).max(2 * libm::cbrt(n_dates as f64).ceil() as usize);
        let bandwidth = width - 1;
        let rows = groups(&panel, spec.quantiles.max(spec.names.len()))?;
        let study = summarize_signal(
            &panel,
            &SignalSpec {
                signal: spec.signal.clone(),
                quantiles: spec.quantiles,
                bandwidth,
                level: spec.level,
            },
            &rows,
            HacKernel::Parzen,
        )?;
        let premia = summarize_premia(
            &panel,
            &FamaMacBethSpec {
                bandwidth,
                level: spec.level,
            },
            &rows,
            HacKernel::Parzen,
        )?;
        horizons.push(SignalHorizon {
            horizon,
            outcomes,
            study,
            premia,
        });
    }
    Ok(EvaluateSignalsFit {
        benchmark: spec.benchmark.clone(),
        cash: spec.cash.clone(),
        as_of: spec.as_of,
        exclusions: panel.exclusions,
        horizons,
    })
}

pub(crate) fn evaluate_signals_example() -> EvaluateSignalsSpec {
    let mut signals = Vec::new();
    let mut returns = Vec::new();
    for (entity, value, first, second) in [
        ("A", 1., -1., None),
        ("B", 1., -0.3, None),
        ("C", 2., 0.1, Some(-0.02)),
        ("D", 3., 0.03, Some(0.04)),
        ("Index", 0., 0.02, Some(0.01)),
        ("Cash", 0., 0.005, Some(0.005)),
    ] {
        if value > 0. {
            signals.push(SignalRelease {
                entity: entity.into(),
                period: 0,
                available: 0,
                member: true,
                values: vec![Some(value)],
            });
        }
        for (period, value) in [(1, Some(first)), (2, second)] {
            returns.push(ReturnRelease {
                entity: entity.into(),
                period,
                available: period,
                value,
            });
        }
    }
    let exits = [
        ("A", SignalExitKind::Default),
        ("B", SignalExitKind::Delisting),
    ]
    .into_iter()
    .map(|(entity, kind)| SignalExit {
        entity: entity.into(),
        period: 1,
        available: 1,
        kind,
    })
    .collect();
    EvaluateSignalsSpec {
        names: vec!["revision".into()],
        signals,
        returns,
        exits,
        benchmark: "Index".into(),
        cash: "Cash".into(),
        as_of: 2,
        signal: "revision".into(),
        horizons: vec![1, 2],
        delays: vec![0],
        quantiles: 2,
        level: 0.95,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(observed: Option<f64>, expected: f64) {
        let value = observed.expect("available estimate");
        assert!((value - expected).abs() < 1e-12, "{value} vs {expected}");
    }

    #[test]
    fn multi_horizon_slopes_and_overlapping_errors_match_r() -> Result<()> {
        let mut spec = EvaluateSignalsSpec {
            names: vec!["value".into(), "noise".into()],
            signal: "value".into(),
            signals: vec![],
            returns: vec![],
            exits: vec![],
            as_of: 251,
            horizons: vec![1, 3, 6, 12],
            ..evaluate_signals_example()
        };
        for t in 0..251 {
            let period = t + 1;
            for i in 1..=15 {
                let value = i * (t % 16 + 1) + 7 * t;
                let score = value % 17 - 8;
                let noise = (i * i * (t % 48 + 11) + 7 * t) % 61 - 30;
                if t < 240 {
                    spec.signals.push(SignalRelease {
                        entity: i.to_string(),
                        period: t,
                        available: t,
                        member: true,
                        values: vec![Some(f64::from(score)), Some(f64::from(noise))],
                    });
                }
                let gross_change = 2 * score + (i * i * i + period * period) % 37 - 18;
                spec.returns.push(ReturnRelease {
                    entity: i.to_string(),
                    period,
                    available: period,
                    value: Some(f64::from(gross_change) / 1000.),
                });
            }
            spec.returns.push(ReturnRelease {
                entity: spec.benchmark.clone(),
                period,
                available: period,
                value: Some(f64::from(period % 5 - 2) / 1000.),
            });
        }
        // tests/golden/signal_evaluation.R, independent lm and calendar Parzen matrix.
        let expected = [
            (
                0.002005774961746682,
                4.256905829635899e-5,
                0.5035651728275148,
            ),
            (
                0.002150892042601094,
                8.905827424025103e-5,
                0.333729851141584,
            ),
            (
                0.002008926568297867,
                1.642319540900956e-4,
                0.8817178469326146,
            ),
            (
                0.002400334095624248,
                2.433337135417022e-4,
                0.7639393571773871,
            ),
        ];
        let result = evaluate_signals(&spec)?;
        assert_eq!(result.horizons.len(), expected.len());
        for ((h, (slope, se, noise_p)), (horizon, windows)) in result
            .horizons
            .iter()
            .zip(expected)
            .zip([(1, 240), (3, 80), (6, 40), (12, 20)])
        {
            assert_eq!(h.horizon, horizon);
            let estimate = &h.premia.delays[0].coefficients[1];
            assert_eq!(estimate.n_dates, 240);
            assert_eq!(estimate.disjoint_windows, windows);
            assert_eq!(estimate.kernel, HacKernel::Parzen);
            close(estimate.mean, slope);
            close(estimate.std_error, se);
            close(h.premia.delays[0].coefficients[2].p_value, noise_p);
        }
        Ok(())
    }

    #[test]
    fn matches_independent_benchmark_relative_cross_sections() -> Result<()> {
        // R: x <- c(1,1,2,3); a <- c(-1,-.3,.1,.03); b <- c(0,.005,-.02,.04)
        // for(y in list(a-.02, (1+a)*(1+b)-1.02*1.01))
        //   print(c(cor(x,y), cor(x,y,method="spearman"), coef(lm(y~x))), digits=16)
        let result = evaluate_signals(&evaluate_signals_example())?;
        let first = &result.horizons[0];
        close(first.study.delays[0].ic.mean, 0.7182801617801645);
        close(
            first.premia.delays[0].coefficients[1].mean,
            0.37727272727272726,
        );
        let second = &result.horizons[1];
        assert_eq!(second.study.spec.bandwidth, 7);
        assert_eq!(second.outcomes[0].exit, Some(SignalExitKind::Default));
        assert_eq!(second.outcomes[1].exit, Some(SignalExitKind::Delisting));
        close(second.outcomes[0].excess, -1.0302);
        close(second.outcomes[1].excess, -0.3267);
        let d = &second.study.delays[0];
        close(d.ic.mean, 0.7427902542166346);
        close(d.rank_ic.mean, 0.737864787372622);
        assert_eq!(d.dates[0].counts, [2, 2]);
        close(d.spread.mean, 0.72285);
        let coefs = &second.premia.delays[0].coefficients;
        close(coefs[0].mean, -1.0048545454545454);
        close(coefs[1].mean, 0.3930454545454546);
        assert!(coefs[1].std_error.is_none());
        Ok(())
    }

    #[test]
    fn delayed_entry_and_missing_terminal_return_keep_original_buckets() -> Result<()> {
        let mut spec = evaluate_signals_example();
        spec.delays.push(1);
        spec.returns.retain(|r| r.entity != "B");
        let fit = evaluate_signals(&spec)?;
        let h = &fit.horizons[0];
        assert_eq!(
            h.outcomes[2].unavailable.as_deref(),
            Some("Terminal return missing or unreleased at period 1")
        );
        assert_eq!(
            h.outcomes[1].unavailable.as_deref(),
            Some("Security exited before entry")
        );
        assert_eq!(h.study.delays[0].dates[0].counts, [2, 2]);
        assert!(h.study.delays[0].dates[0].quantiles[0].is_none());
        assert!(h.study.delays[0].spread.mean.is_none());
        assert_eq!(h.study.delays[1].dates[0].matched, 2);
        assert_eq!(fit.horizons[1].study.delays[1].dates[0].matched, 0);
        Ok(())
    }

    #[test]
    fn benchmark_and_cash_must_be_observable() -> Result<()> {
        let mut spec = evaluate_signals_example();
        spec.returns.retain(|r| r.entity != "Cash");
        let h = &evaluate_signals(&spec)?.horizons[1];
        close(h.outcomes[0].excess, -1.0302);
        assert_eq!(
            h.outcomes[1].unavailable.as_deref(),
            Some("Cash return missing or unreleased at period 2")
        );
        spec.returns.retain(|r| r.entity != "Index");
        let h = &evaluate_signals(&spec)?.horizons[1];
        assert!(h.outcomes.iter().all(|x| x.excess.is_none()));
        assert_eq!(h.premia.delays[0].coefficients[0].n_dates, 0);
        assert!(
            h.outcomes[0]
                .unavailable
                .as_ref()
                .is_some_and(|s| s.starts_with("Benchmark"))
        );
        Ok(())
    }

    #[test]
    fn later_signals_revisions_and_exits_cannot_rewrite_decisions() -> Result<()> {
        let mut spec = evaluate_signals_example();
        let baseline = evaluate_signals(&spec)?;
        spec.signals.push(SignalRelease {
            available: 1,
            member: false,
            ..spec.signals[2].clone()
        });
        spec.returns.push(ReturnRelease {
            available: 3,
            value: Some(-1.),
            ..spec.returns[4].clone()
        });
        spec.exits.push(SignalExit {
            entity: "D".into(),
            period: 1,
            available: 3,
            kind: SignalExitKind::Default,
        });
        let replay = evaluate_signals(&spec)?;
        assert_eq!(replay.horizons, baseline.horizons);
        assert_eq!(replay.exclusions[0].source_row, 4);
        Ok(())
    }

    #[test]
    fn short_quarterly_study_preserves_calendar_and_shared_benchmarks() -> Result<()> {
        let mut spec = evaluate_signals_example();
        spec.signals = (0..12)
            .flat_map(|i| {
                spec.signals.iter().cloned().map(move |mut s| {
                    s.period = 3 * i;
                    s.available = s.period;
                    s
                })
            })
            .collect();
        spec.exits.clear();
        spec.delays = vec![0, 2];
        spec.horizons = vec![12];
        spec.as_of = 47;
        spec.returns = (1..=47)
            .flat_map(|period| {
                ["A", "B", "C", "D", "Index"]
                    .into_iter()
                    .enumerate()
                    .map(move |(i, entity)| ReturnRelease {
                        period,
                        available: period,
                        entity: entity.into(),
                        value: Some((i as f64 + 1.) * (period % 5) as f64 * 0.001),
                    })
            })
            .collect();
        let result = evaluate_signals(&spec)?;
        let h = &result.horizons[0];
        for d in &h.study.delays {
            assert_eq!(d.spread.disjoint_windows, 3);
            assert_eq!(d.spread.n_dates, 12);
            assert!(d.spread.mean.is_some() && d.spread.p_value.is_none());
        }
        // Twelve-month benchmark products tabulated by decision
        // and delay from the independent five-month release cycle.
        let benchmarks = [
            (0, 0, 0.12097192219657638),
            (0, 2, 0.14333503871741815),
            (3, 0, 0.12643846179056006),
            (3, 2, 0.12097192219657638),
            (6, 0, 0.13212587167116885),
            (6, 2, 0.12643846179056006),
            (9, 0, 0.10987319029364007),
            (9, 2, 0.13212587167116885),
            (12, 0, 0.14333503871741815),
            (12, 2, 0.10987319029364007),
            (15, 0, 0.12097192219657638),
            (15, 2, 0.14333503871741815),
            (18, 0, 0.12643846179056006),
            (18, 2, 0.12097192219657638),
            (21, 0, 0.13212587167116885),
            (21, 2, 0.12643846179056006),
            (24, 0, 0.10987319029364007),
            (24, 2, 0.13212587167116885),
            (27, 0, 0.14333503871741815),
            (27, 2, 0.10987319029364007),
            (30, 0, 0.12097192219657638),
            (30, 2, 0.14333503871741815),
            (33, 0, 0.12643846179056006),
            (33, 2, 0.12097192219657638),
        ];
        assert_eq!(h.outcomes.len(), 96);
        for (period, delay, value) in benchmarks {
            let rows: Vec<_> = h
                .outcomes
                .iter()
                .filter(|r| r.period == period && r.delay == delay)
                .collect();
            assert_eq!(rows.len(), 4);
            for row in rows {
                close(row.benchmark, value);
            }
        }
        spec.returns
            .retain(|r| r.entity != "Index" || r.period != 1);
        let result = evaluate_signals(&spec)?;
        let first = &result.horizons[0].outcomes;
        assert_eq!(
            first.iter().filter(|row| row.benchmark.is_none()).count(),
            4
        );
        assert!(
            first
                .iter()
                .filter(|row| row.period == 0 && row.delay == 0)
                .all(|row| row.unavailable == first[0].unavailable)
        );
        Ok(())
    }

    #[test]
    fn reject_ambiguous_exits_horizons_and_excessive_work() {
        let mut spec = evaluate_signals_example();
        spec.exits.push(spec.exits[0].clone());
        assert!(evaluate_signals(&spec).is_err());
        spec.exits.clear();
        for horizons in [vec![], vec![0], vec![1, 1], vec![usize::MAX]] {
            spec.horizons = horizons;
            assert!(evaluate_signals(&spec).is_err());
        }
    }
}
