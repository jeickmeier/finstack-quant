//! Compare dated security selections or asset-class signals against a common
//! benchmark across holding periods. Fama and MacBeth (1973), JPE 81, 607–636.
//!
//! Predictors use the vintage known at the decision. Returns and exits
//! use information available through the scoring date. The first return
//! after a delay of `d` at decision `t` ends at `t + d + 1`. A horizon of
//! `h` ends at `t + d + h` and must mature before scoring. A complete loss
//! leaves zero wealth even if later cash returns are missing.

use crate::{
    FamaMacBethFit, FamaMacBethSpec, HacKernel, ReturnRelease, SignalExclusion, SignalRelease,
    SignalSpec, SignalStudy, check_workspace,
    signals::{
        forward::{end_period, holding_return, prepare},
        study::{groups, summarize_premia, summarize_signal},
    },
};
use finstack_quant_core::{Error, Result, math::elementary};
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
    /// Nonblank security identifier distinct from the benchmark and cash
    /// labels. Use a new identifier following any relisting.
    pub entity: String,
    /// Last period earning a security return, inclusive. A delayed entry
    /// after this period has no security outcome. Otherwise cash accrues
    /// on any remaining proceeds from the next period onward.
    pub period: i32,
    /// First observable period of the event, at or after the exit.
    pub available: i32,
    /// Economic reason the security ceases trading.
    pub kind: SignalExitKind,
}

/// Frozen signals, tradable universe, benchmark and terminal proceeds on one period grid.
///
/// Use the same period frequency and exact security identifiers across
/// the signal, return and exit archives. A holding window with decision
/// `t`, delay `d` and horizon `h` earns returns ending in periods
/// `t + d + 1` through `t + d + h`, inclusive.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EvaluateSignalsSpec {
    /// One or more nonblank names, unique after trimming, in signal-value
    /// order. The regression uses every column and reserves `intercept`.
    pub names: Vec<String>,
    /// Nonempty [`crate::SignalRelease`] history with one value or explicit
    /// missing entry per name. Each entity and decision period uses the
    /// latest release known then, including its membership flag. Revisions
    /// must have distinct availability periods.
    pub signals: Vec<SignalRelease>,
    /// One-period [`crate::ReturnRelease`] history for securities, benchmark
    /// and cash. Use simple decimal returns of at least −1, including exit
    /// proceeds in the terminal return. The latest vintage available by
    /// `as_of` wins for each entity and period. An explicit missing value
    /// does not fall back to a previous vintage.
    pub returns: Vec<ReturnRelease>,
    /// At most one terminal event per security. Defaults to no exits.
    /// Only events observable by `as_of` affect the outcome. Missing
    /// returns never imply an exit.
    #[serde(default)]
    pub exits: Vec<SignalExit>,
    /// Identifier of the common benchmark in returns, for example an index or cash.
    pub benchmark: String,
    /// Identifier of the reinvestment series after an exit. May equal benchmark.
    pub cash: String,
    /// Inclusive cutoff for observing returns, revisions and exits. A later
    /// cutoff can change outcomes while leaving a past decision fixed.
    pub as_of: i32,
    /// Exact column name from `names` for correlations and portfolio sorting.
    pub signal: String,
    /// Nonempty list of distinct positive holding lengths in output order,
    /// for example 1, 3, 6 and 12 on a monthly grid.
    pub horizons: Vec<usize>,
    /// Nonempty list of distinct nonnegative waiting periods. Use `[0]`
    /// for immediate entry after the decision. Each window end must fit
    /// the signed 32-bit period grid.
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
    /// Terminal event published by the cutoff with exit period no later
    /// than the window end. Can include an exit before delayed entry.
    pub exit: Option<SignalExitKind>,
    /// Security total return in decimals, including cash reinvestment after exit.
    /// Absent before maturity, after an exit before entry, or if a required
    /// security, terminal or reinvestment return is missing.
    pub total: Option<f64>,
    /// Compounded decimal return over the same window, absent for an
    /// immature or incomplete benchmark path. Computed even if `total` is missing.
    pub benchmark: Option<f64>,
    /// Total minus benchmark, in decimal units. This can be below −1.
    /// Absent whenever either component is unavailable.
    pub excess: Option<f64>,
    /// Reason for a missing excess return, absent on success. Security
    /// problems take precedence when both paths are unavailable.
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
    /// Identifier of the benchmark compounded separately for each holding window.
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
    crate::checks::check_work(windows.saturating_mul(total), "Signal evaluation")?;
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
/// # References
///
/// Fama and MacBeth (1973), [Risk, Return, and Equilibrium: Empirical Tests](https://doi.org/10.1086/260061).
/// The multi-horizon alignment, cash treatment and overlap controls here
/// specify how the cross-sectional regressions are applied to dated signals.
///
/// # Arguments
///
/// * `spec` - An [`crate::EvaluateSignalsSpec`] on one integer period grid.
///   List characteristic names in snapshot column order and select one by
///   exact name for sorting. Include one or more dated signal releases and
///   identify the benchmark and post-exit cash series in the return archive.
///   Use simple decimal returns, including terminal proceeds. Specify one
///   or more distinct positive holding lengths and distinct nonnegative
///   entry delays in periods. `as_of` limits outcome revisions. Each decision
///   freezes its own membership and predictors. Choose at least two portfolios
///   and a two-sided confidence level strictly between zero and one.
///
/// # Returns
///
/// Common snapshot exclusions and one set of outcomes, portfolio
/// statistics and regression summaries per requested horizon, in order.
/// Missing paths remain visible with reasons. Short histories can support
/// descriptive estimates even when uncertainty cannot be reported.
/// Check the contributing dates before comparing different horizons.
///
/// # Errors
///
/// Rejects duplicate releases, invalid labels, malformed returns, inconsistent
/// exit dates, invalid settings, excessive work and nonfinite calculations.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{EvaluateSignalsSpec, ReturnRelease, SignalRelease, evaluate_signals};
///
/// let signals = [("A", 1.), ("B", 2.), ("C", 3.), ("D", 4.)]
///     .into_iter()
///     .map(|(entity, score)| SignalRelease {
///         entity: entity.into(), period: 0, available: 0,
///         member: true, values: vec![Some(score)],
///     })
///     .collect();
/// let returns = [("A", -0.04), ("B", 0.02), ("C", 0.01), ("D", 0.03), ("index", 0.01)]
///     .into_iter()
///     .map(|(entity, value)| ReturnRelease {
///         entity: entity.into(), period: 1, available: 1, value: Some(value),
///     })
///     .collect();
/// let fit = evaluate_signals(&EvaluateSignalsSpec {
///     names: vec!["value".into()], signals, returns, exits: vec![],
///     benchmark: "index".into(), cash: "cash".into(), as_of: 1,
///     signal: "value".into(), horizons: vec![1, 2], delays: vec![0],
///     quantiles: 2, level: 0.95,
/// })?;
/// assert_eq!(fit.horizons[0].outcomes.len(), 4);
/// assert!(fit.horizons[0].outcomes[0].excess.is_some());
/// assert!(fit.horizons[1].outcomes[0].unavailable.is_some());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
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
        let width = (4usize.saturating_mul(horizon))
            .max(2 * elementary::cbrt(n_dates as f64).ceil() as usize);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::evaluation::evaluate_signals_example;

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
        // tests/reference/signal_evaluation.R, independent lm and calendar Parzen matrix.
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
