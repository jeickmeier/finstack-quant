//! Four synthetic studies, using the same observations as the Python and TypeScript clients.
//! Run with `cargo run -p finstack-quant --example finance_research`.
use finstack_quant::{
    analytics, econ, features,
    models::factor::{FactorCovarianceMatrix, FactorId},
};
use serde_json::Value;
use std::collections::BTreeMap;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn managers(sleeves: &[[f64; 21]]) -> Result<()> {
    // Benchmark, ten core sleeves and ten satellite sleeves. Form 100 monthly
    // rebalanced 50/50 blends. Cash earns zero throughout this study.
    let benchmark: Vec<_> = sleeves.iter().map(|row| row[0]).collect();
    let names: Vec<_> = (0..100).map(|i| format!("blend{i:02}")).collect();
    let mut observations = Vec::new();
    for row in sleeves {
        observations.push(row[0]);
        for a in &row[1..11] {
            for b in &row[11..] {
                observations.push((a + b) / 2.);
            }
        }
    }

    let regression = econ::LinearSpec {
        names: vec!["market".into()],
        intercept: true,
        covariance: econ::Covariance::Hac {
            kernel: econ::HacKernel::Bartlett,
            bandwidth: 2,
        },
        level: 0.95,
        periods: None,
        weights: None,
        clusters: None,
        other_clusters: None,
    };
    let mut estimates = Vec::new();
    for i in 0..names.len() {
        let returns: Vec<_> = observations
            .as_chunks::<101>()
            .0
            .iter()
            .map(|row| row[i + 1])
            .collect();
        let fit = econ::linear(&benchmark, &returns, &regression)?;
        let sharpe = analytics::sharpe(&returns, 0., 12.)?;
        estimates.push((sharpe, fit.coefficients));
    }
    // Even though we display only the leader, the family includes every blend.
    let settings = econ::JointMetricSpec {
        names: std::iter::once("market".into())
            .chain(names.iter().cloned())
            .collect(),
        seed: 42,
        block_length: 3,
        replications: 9999,
        level: 0.95,
        null_values: names.iter().map(|key| (key.clone(), 0.5)).collect(),
        alternative: econ::Alternative::Greater,
        adjustment: econ::PValueAdjustment::RomanoWolf,
    };
    let tests = econ::joint_metric_test(
        &observations,
        |sample| {
            let mut hits = BTreeMap::new();
            for (i, key) in names.iter().enumerate() {
                let wins = sample
                    .as_chunks::<101>()
                    .0
                    .iter()
                    .filter(|row| row[i + 1] > row[0])
                    .count();
                hits.insert(key.clone(), wins as f64 / sleeves.len() as f64);
            }
            Ok(econ::MetricValues::Named(hits))
        },
        &settings,
    )?;
    let (i, (sharpe, coefficients)) = estimates
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| a.0.total_cmp(&b.0))
        .ok_or("empty candidate set")?;
    let leader = &tests.metrics[i];
    assert_eq!(leader.name, "blend16");
    assert!((leader.estimate - 46. / 60.).abs() < 1e-12);
    assert!(leader.adjusted_p_value >= leader.p_value);
    println!(
        "{} · annual Sharpe {sharpe:.3}, monthly alpha {:.2}%, beta {:.3}, hit rate {:.1}%, raw p {:.4}, adjusted p {:.4}",
        leader.name,
        100. * coefficients[0],
        coefficients[1],
        100. * leader.estimate,
        leader.p_value,
        leader.adjusted_p_value
    );
    Ok(())
}

fn credit(levels: &[[f64; 2]]) -> Result<()> {
    // The first 72 observations set the hedge and scale. Changes in credit
    // spreads are in bp, so the lag-zero factor covariance is in bp².
    let train = &levels[..72];
    let changes = |i: usize| {
        train
            .windows(2)
            .map(|pair| pair[1][i] - pair[0][i])
            .collect::<Vec<_>>()
    };
    let covariance = econ::correlogram(
        &changes(0),
        &econ::CorrelogramSpec {
            periods: None,
            other: Some(changes(1)),
            max_lag: 1,
            fit_df: 0,
            bandwidth: 0,
            kernel: econ::HacKernel::Bartlett,
            demean: true,
        },
    )?
    .long_run_covariance;
    let names = ["issuer", "index"];
    let ids = names.map(FactorId::new);
    let factors = FactorCovarianceMatrix::new(ids.to_vec(), covariance.concat())?;
    let rho = factors
        .correlation(&ids[0], &ids[1])?
        .ok_or("training changes must each have positive variance for correlation")?;

    let study = econ::spread_study(
        levels.as_flattened(),
        &econ::SpreadStudySpec {
            names: names.map(String::from).to_vec(),
            periods: (0..i32::try_from(levels.len())?).collect(),
            train_end: 71,
            report: econ::ReversionSpec {
                regression: econ::AdfRegression::Constant,
                lags: 1,
                bandwidth: 2,
                max_lag: 5,
                horizons: vec![2, 4],
                interval: econ::HalfLifeSpec {
                    seed: 42,
                    level: 0.95,
                    replications: 999,
                },
            },
            weights: None,
        },
    )?;
    assert_eq!(study.holdout_spread.len(), 48);
    let test = study.engle_granger.ok_or("missing pair test")?;
    assert!((test.hedge_ratio - 1.35430402124).abs() < 1e-9);
    let interval = study.holdout.half_life_interval.ok_or("missing interval")?;
    let upper = interval
        .upper
        .map_or_else(|| "unbounded".into(), |v| format!("{v:.2}"));
    println!(
        "Credit · training move correlation {rho:.3}, hedge {:.3}, cointegration p {:.4}, holdout {:?}, CUSUM break {}, half-life {:.2} periods (95% range {:.2} to {upper}), latest frozen z {:.2}",
        test.hedge_ratio,
        test.p_value,
        study.holdout.evidence,
        study.holdout.break_detected.ok_or("missing CUSUM")?,
        interval.half_life.ok_or("missing half-life")?,
        interval.lower.ok_or("missing lower bound")?,
        study.holdout_z_scores.last().ok_or("empty holdout")?
    );
    Ok(())
}

fn signals(scores: &[[f64; 8]], outcomes: &[[f64; 8]]) -> Result<()> {
    // Signal rows begin at t=0. The first return ends at t=1. Each
    // cross-section is observed together, before its future returns.
    let mut signals = Vec::new();
    for (t, cross_section) in scores.iter().enumerate() {
        let period = i32::try_from(t)?;
        let z = features::transform_cross_sectional(
            &cross_section.map(Some),
            &vec![period.to_string(); 8],
            features::CrossSectionalOp::Zscore,
            None,
            None,
        )?;
        for (i, value) in z.into_iter().enumerate() {
            signals.push(econ::SignalRelease {
                entity: format!("asset{i}"),
                period,
                available: period,
                values: vec![value],
                member: true,
            });
        }
    }
    let mut returns = Vec::new();
    for (t, cross_section) in outcomes.iter().enumerate() {
        let period = i32::try_from(t + 1)?;
        for (i, &value) in cross_section.iter().enumerate() {
            returns.push(econ::ReturnRelease {
                entity: format!("asset{i}"),
                period,
                available: period,
                value: Some(value),
            });
        }
    }
    let panel = econ::forward_returns(&econ::ForwardSpec {
        names: vec!["value".into()],
        horizon: 2,
        delays: vec![0, 1, 2],
        as_of: i32::try_from(outcomes.len())?,
        signals,
        returns,
    })?;
    let study = econ::signal_study(
        &panel,
        &econ::SignalSpec {
            signal: "value".into(),
            quantiles: 4,
            bandwidth: 2,
            level: 0.95,
        },
    )?;
    let prices = econ::fama_macbeth(
        &panel,
        &econ::FamaMacBethSpec {
            bandwidth: 2,
            level: 0.95,
        },
    )?;
    assert_eq!(study.delays.len(), 3);
    assert!((study.delays[0].ic.mean.ok_or("missing IC")? - 0.26052748768).abs() < 1e-9);
    for (h, d) in study.delays.iter().enumerate() {
        let premium = &prices.delays[h].coefficients[1];
        println!(
            "Delay {h} · IC {:.3}, rank IC {:.3}, top minus bottom {:.2}%, premium {:.2}%, HAC p {:.4}",
            d.ic.mean.ok_or("missing IC")?,
            d.rank_ic.mean.ok_or("missing rank IC")?,
            100. * d.spread.mean.ok_or("missing spread")?,
            100. * premium.mean.ok_or("missing premium")?,
            premium.p_value.ok_or("missing test")?
        );
    }
    Ok(())
}

fn risk(returns: &[f64]) -> Result<()> {
    // Freeze one-day 90% VaR and ES before each of the final 60 observations.
    for (name, model) in [
        ("Historical", econ::RiskModel::Historical),
        ("GARCH", econ::RiskModel::Garch(econ::GarchSpec::default())),
    ] {
        let replay = econ::risk_replay(
            returns,
            &econ::RiskReplaySpec {
                periods: (0..i32::try_from(returns.len())?).collect(),
                confidence: 0.90,
                bandwidth: 0,
                window: 240,
                expanding: true,
                model,
            },
        )?;
        assert_eq!(replay.forecasts.len(), 60);
        let bt = replay.backtest.ok_or("no valid risk forecasts")?;
        if name == "Historical" {
            assert_eq!(bt.breaches, 7);
        }
        let show = |p: Option<f64>| p.map_or_else(|| "unavailable".into(), |v| format!("{v:.4}"));
        println!(
            "{name} · {} breaches in {} days, coverage p {}, independence p {}, joint VaR/ES p {}, {} failed forecasts",
            bt.breaches,
            bt.n_obs,
            show(bt.kupiec.p_value),
            show(bt.independence.p_value),
            show(bt.joint_calibration.p_value),
            replay.failed
        );
    }
    Ok(())
}

fn main() -> Result<()> {
    let data: Value = serde_json::from_str(include_str!("../econ/examples/finance_research.json"))?;
    let sleeves: Vec<[f64; 21]> = serde_json::from_value(data["sleeves"].clone())?;
    let spreads: Vec<[f64; 2]> = serde_json::from_value(data["credit"].clone())?;
    let scores: Vec<[f64; 8]> = serde_json::from_value(data["signals"].clone())?;
    let outcomes: Vec<[f64; 8]> = serde_json::from_value(data["returns"].clone())?;
    let returns: Vec<f64> = serde_json::from_value(data["portfolio"].clone())?;
    managers(&sleeves)?;
    credit(&spreads)?;
    signals(&scores, &outcomes)?;
    risk(&returns)
}
