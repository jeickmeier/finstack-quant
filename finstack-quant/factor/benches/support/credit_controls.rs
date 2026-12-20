//! Frozen independent decimal references. See credit_controls/README.md.

use std::collections::BTreeMap;

use finstack_quant_factor::credit::FactorCovarianceForecast;
use finstack_quant_factor::credit::calibration::{
    CovarianceStrategy, CreditCalibrationConfig, CreditCalibrationInputs,
};
use finstack_quant_factor::credit::decomposition::{LevelsAtDate, decompose_levels};
use finstack_quant_factor::credit::hierarchy::{
    AdderVolSource, BetaSource, CreditFactorModel, CreditModelSource, IssuerBetaMode,
    ResidualUnavailable, VolModel,
};
use serde::Deserialize;

type Levels = BTreeMap<String, f64>;

#[derive(Deserialize)]
struct Issuer {
    id: String,
    tags: BTreeMap<String, String>,
    duration: f64,
    loading: Vec<(BetaSource, f64, Option<[f64; 2]>)>,
    risk: [f64; 4],
    source: String,
}

#[derive(Deserialize)]
struct Risk {
    input_id: String,
    cov: Vec<f64>,
    quarter: Vec<f64>,
    shrink: Option<f64>,
}

#[derive(Deserialize)]
pub(crate) struct Control {
    calendar_id: String,
    dts: bool,
    modes: BTreeMap<String, usize>,
    histogram: Option<BTreeMap<String, usize>>,
    rows: Vec<Issuer>,
    dates: Vec<String>,
    generic: f64,
    sizes: Vec<BTreeMap<String, usize>>,
    levels: Vec<Levels>,
    history: BTreeMap<String, Vec<f64>>,
    risk: BTreeMap<String, Risk>,
}

fn close(actual: f64, expected: f64) {
    let tolerance = if expected != 0.0 && expected.abs() < 1e-100 {
        expected.abs() * 1e-13
    } else {
        1e-10 * expected.abs().max(1.0)
    };
    assert!(
        (actual - expected).abs() <= tolerance,
        "{actual} != {expected} ± {tolerance}"
    );
}

fn optional(actual: Option<f64>, expected: Option<f64>) {
    if let Some(expected) = expected {
        close(actual.unwrap(), expected);
    } else {
        assert!(actual.is_none());
    }
}

fn vector(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (&a, &e) in actual.iter().zip(expected) {
        close(a, e);
    }
}

pub(crate) fn bucket(actual: &Levels, expected: &Levels) {
    assert_eq!(actual.len(), expected.len());
    for (key, &e) in expected {
        close(actual[key], e);
    }
}

impl Control {
    pub(crate) fn load(name: &str) -> Self {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/benches/support/credit_controls/"
        );
        let data = std::fs::read(format!("{path}{name}.json")).unwrap();
        serde_json::from_slice(&data).unwrap()
    }

    pub(crate) fn preflight(
        name: &str,
        config: &CreditCalibrationConfig,
        inputs: &CreditCalibrationInputs,
        call: impl FnOnce() -> CreditFactorModel,
    ) -> (Self, CreditFactorModel) {
        let control = Self::load(name);
        let model = call();
        control.check(&model, config, inputs);
        (control, model)
    }

    pub(crate) fn snapshot(&self, snapshot: &LevelsAtDate) {
        assert_eq!(snapshot.date.to_string(), *self.dates.last().unwrap());
        assert_eq!(snapshot.issuers.len(), self.rows.len());
        assert_eq!(snapshot.adder.len(), self.rows.len());
        assert_eq!(snapshot.by_level.len(), self.levels.len());
        close(snapshot.generic, self.generic);
        for (a, e) in snapshot.by_level.iter().zip(&self.levels) {
            bucket(&a.values, e);
        }
        for (row, (id, &adder)) in self.rows.iter().zip(&snapshot.adder) {
            assert_eq!(id.as_str(), row.id);
            let membership = &snapshot.issuers[id];
            assert_eq!(membership.tags.0, row.tags);
            assert!(membership.proxy_source.is_none());
            optional(membership.spread_duration, self.dts.then_some(row.duration));
            assert_eq!(membership.betas.levels.len(), self.levels.len());
            close(membership.betas.pc, row.loading[0].1);
            for (&beta, loading) in membership.betas.levels.iter().zip(&row.loading[1..]) {
                close(beta, loading.1);
            }
            assert_eq!(membership.folded.len(), self.levels.len());
            assert!(membership.folded.iter().all(|fold| !fold));
            close(adder, row.risk[0]);
        }
    }

    pub(crate) fn check(
        &self,
        model: &CreditFactorModel,
        config: &CreditCalibrationConfig,
        inputs: &CreditCalibrationInputs,
    ) {
        let CreditModelSource::CalibratedV1 {
            config: retained,
            inputs: decimal,
            input_id,
            calendar_id,
        } = &model.source
        else {
            panic!("calibration lost its source");
        };
        assert_eq!(retained.as_ref(), config);
        assert_eq!(decimal.as_ref(), inputs);
        assert_eq!(*calendar_id, self.calendar_id);
        assert_eq!(model.as_of, inputs.as_of);
        assert_eq!(model.panel_frequency, config.panel_frequency);
        assert_eq!(model.hierarchy, config.hierarchy);
        assert_eq!(model.policy, config.policy);
        assert_eq!(model.bucket_weighting, config.bucket_weighting);
        assert_eq!(model.use_returns_or_levels, config.use_returns_or_levels);
        assert_eq!(model.diagnostics.bucket_sizes_per_level, self.sizes);
        assert_eq!(model.diagnostics.mode_counts, self.modes);
        assert_eq!(model.diagnostics.r_squared_histogram, self.histogram);
        assert!(model.diagnostics.fold_ups.is_empty());
        assert!((model.anchor_state.pc - self.generic).abs() < 1e-10);
        close(model.anchor_state.pc, self.generic);
        assert_eq!(model.anchor_state.by_level.len(), self.levels.len());
        for (a, e) in model.anchor_state.by_level.iter().zip(&self.levels) {
            bucket(&a.values, e);
        }
        let histories = model.factor_histories.as_ref().unwrap();
        assert_eq!(
            histories
                .dates
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
            self.dates
        );
        let covariance = &model.config.covariance;
        assert_eq!(covariance.factor_ids().len(), self.history.len());
        assert_eq!(histories.values.len(), self.history.len());
        for (id, (name, reference)) in covariance.factor_ids().iter().zip(&self.history) {
            assert_eq!(id.as_str(), name);
            vector(&histories.values[id], reference);
        }
        let strategy = match config.covariance_strategy {
            CovarianceStrategy::LedoitWolf => "lw",
            CovarianceStrategy::Diagonal => "diag",
            CovarianceStrategy::FullSampleRepaired => "full",
            _ => panic!("unqualified strategy"),
        };
        let risk = &self.risk[strategy];
        assert_eq!(*input_id, risk.input_id);
        let diag = model.diagnostics.covariance.as_ref().unwrap();
        assert_eq!(diag.vol_model, config.vol_model);
        assert_eq!(diag.annualization_factor.to_bits(), 12.0f64.to_bits());
        let span = diag.observation_span.as_ref().unwrap();
        assert_eq!(span.start.to_string(), self.dates[0]);
        assert_eq!(span.end.to_string(), *self.dates.last().unwrap());
        assert_eq!(diag.observation_count, self.dates.len());
        optional(diag.shrinkage_intensity, risk.shrink);
        vector(covariance.as_slice(), &risk.cov);
        let forecast = FactorCovarianceForecast::new(model);
        let future = forecast.covariance_at(0.25).unwrap();
        assert_eq!(future.factor_ids(), covariance.factor_ids());
        vector(future.as_slice(), &risk.quarter);
        assert_eq!(model.issuer_betas.len(), self.rows.len());
        for (row, reference) in model.issuer_betas.iter().zip(&self.rows) {
            assert_eq!(row.issuer_id.as_str(), reference.id);
            assert_eq!(row.tags.0, reference.tags);
            close(row.spread_duration, reference.duration);
            let [adder, variance, vol, quarter] = reference.risk;
            close(row.adder_at_anchor, adder);
            close(row.adder_vol_annualized, vol);
            let var = match model.vol_state.idiosyncratic[&row.issuer_id] {
                VolModel::Sample { variance } | VolModel::Ewma { variance } => variance,
                _ => panic!("unqualified vol model"),
            };
            close(var, variance);
            close(
                forecast.idiosyncratic_vol(&row.issuer_id, 0.25).unwrap(),
                quarter,
            );
            let source = match reference.source.as_str() {
                "from_history" => AdderVolSource::FromHistory,
                "caller_supplied" => AdderVolSource::CallerSupplied,
                "proxy" => AdderVolSource::BucketPeerProxy {
                    peer_bucket: "IG".into(),
                    eligible_count: 2,
                    reason: ResidualUnavailable::Singleton,
                },
                _ => panic!("missing volatility provenance"),
            };
            assert_eq!(row.adder_vol_source, source);
            let fitted = reference.loading[0].0 == BetaSource::Fitted;
            assert_eq!(
                row.mode,
                if fitted {
                    IssuerBetaMode::IssuerBeta
                } else {
                    IssuerBetaMode::BucketOnly
                }
            );
            assert_eq!(
                row.level_fit_quality.len(),
                if fitted { self.levels.len() } else { 0 }
            );
            assert_eq!(row.betas.levels.len(), self.levels.len());
            assert_eq!(row.loadings.len(), reference.loading.len());
            for (i, (decision, &(source, beta, quality))) in
                row.loadings.iter().zip(&reference.loading).enumerate()
            {
                assert_eq!(decision.source, source);
                assert_eq!(
                    decision.reason.as_deref(),
                    (source == BetaSource::UnitProxy).then_some("non-refining hierarchy level")
                );
                assert_eq!(
                    decision.aligned_count,
                    if quality.is_some() {
                        self.dates.len()
                    } else {
                        0
                    }
                );
                optional(decision.raw_slope, quality.map(|_| beta));
                close(decision.applied, beta);
                close(
                    if i == 0 {
                        row.betas.pc
                    } else {
                        row.betas.levels[i - 1]
                    },
                    beta,
                );
                let stats = if i == 0 {
                    row.fit_quality.as_ref()
                } else {
                    row.level_fit_quality.get(i - 1).and_then(Option::as_ref)
                };
                if let Some([r2, rms]) = quality {
                    let stats = stats.unwrap();
                    assert_eq!(stats.n_obs, self.dates.len());
                    close(stats.r_squared, r2);
                    close(stats.residual_std, rms);
                } else {
                    assert!(stats.is_none());
                }
            }
        }
        let generic = *inputs.generic_factor.values.last().unwrap();
        self.snapshot(
            &decompose_levels(model, &inputs.as_of_spreads, generic, inputs.as_of, None).unwrap(),
        );
    }
}
