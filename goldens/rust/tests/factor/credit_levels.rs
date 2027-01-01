//! Three-level credit factor models against NumPy.

use finstack_quant_factor::credit::calibration::{
    CovarianceStrategy, CreditCalibrationConfig, CreditCalibrationInputs, CreditCalibrator,
};
use finstack_quant_factor::credit::decomposition::decompose_levels;
use finstack_quant_factor::credit::hierarchy::{CreditFactorModel, IssuerBetas};
use finstack_quant_goldens::data_path;
use finstack_quant_goldens::suite::{GoldenSuite, load_suite_from_path};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    config: CreditCalibrationConfig,
    inputs: CreditCalibrationInputs,
    issuers: Vec<Issuer>,
    factors: Vec<Factor>,
    covariance: BTreeMap<String, Vec<f64>>,
    shrinkage_intensity: f64,
    diagnostics: Diagnostics,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Diagnostics {
    mode_counts: BTreeMap<String, usize>,
    r_squared_histogram: Option<BTreeMap<String, usize>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Issuer {
    id: String,
    betas: Vec<f64>,
    quality: Vec<Quality>,
    adder: f64,
    volatility: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Quality {
    r_squared: f64,
    residual_std: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Factor {
    id: String,
    anchor: f64,
    history: Vec<f64>,
}

struct Reference {
    case: Case,
    bound: f64,
}

/// The case with 36 changes and the one with three.
fn references() -> [Reference; 2] {
    let suite: GoldenSuite<Case> =
        load_suite_from_path(data_path("models/credit_levels.json")).expect("golden suite");
    let bound = suite.meta.extra["tolerance"]["absolute"]
        .as_f64()
        .expect("recorded tolerance");
    let cases: [Case; 2] = suite
        .cases
        .try_into()
        .unwrap_or_else(|cases: Vec<Case>| panic!("two cases, got {}", cases.len()));
    cases.map(|case| Reference { case, bound })
}

impl Reference {
    fn calibrate(&self, strategy: CovarianceStrategy) -> CreditFactorModel {
        let mut config = self.case.config.clone();
        config.covariance_strategy = strategy;
        CreditCalibrator::new(config)
            .calibrate(self.case.inputs.clone())
            .unwrap_or_else(|error| panic!("{}: {error}", self.case.id))
    }

    fn close(&self, actual: &[f64], expected: &[f64], label: &str) {
        let label = format!("{}: {label}", self.case.id);
        assert_eq!(actual.len(), expected.len(), "{label}");
        for (i, (actual, expected)) in actual.iter().zip(expected).enumerate() {
            assert!(
                (actual - expected).abs() <= self.bound,
                "{label} {i}: got {actual}, expected {expected} within {}",
                self.bound
            );
        }
    }

    /// Compare one issuer's generic and level betas.
    fn betas(&self, actual: &IssuerBetas, issuer: &Issuer) {
        let actual: Vec<f64> = std::iter::once(actual.pc)
            .chain(actual.levels.iter().copied())
            .collect();
        self.close(&actual, &issuer.betas, &format!("{} beta", issuer.id));
    }

    /// Compare the generic value and every bucket value on the anchor date.
    fn anchors<'a>(&self, generic: f64, buckets: impl Iterator<Item = &'a f64>) {
        let actual: Vec<f64> = std::iter::once(generic).chain(buckets.copied()).collect();
        let expected: Vec<f64> = self.case.factors.iter().map(|f| f.anchor).collect();
        self.close(&actual, &expected, "anchor of factor");
    }
}

#[test]
fn issuer_betas_fits_and_residual_risk_match_sequential_least_squares() {
    for reference in references() {
        let model = reference.calibrate(CovarianceStrategy::FullSampleRepaired);
        assert_eq!(model.issuer_betas.len(), reference.case.issuers.len());
        for (row, issuer) in model.issuer_betas.iter().zip(&reference.case.issuers) {
            let id = &issuer.id;
            assert_eq!(row.issuer_id.as_str(), id);
            reference.betas(&row.betas, issuer);
            reference.close(
                &[row.adder_at_anchor, row.adder_vol_annualized],
                &[issuer.adder, issuer.volatility],
                &format!("{id} anchor adder and volatility"),
            );
            let fits: Vec<_> = row
                .fit_quality
                .iter()
                .chain(row.level_fit_quality.iter().flatten())
                .collect();
            assert_eq!(fits.len(), issuer.quality.len(), "{id}");
            for (fit, expected) in fits.iter().zip(&issuer.quality) {
                reference.close(
                    &[fit.r_squared, fit.residual_std],
                    &[expected.r_squared, expected.residual_std],
                    &format!("{id} R squared and residual"),
                );
            }
        }
        let expected = &reference.case.diagnostics;
        assert_eq!(model.diagnostics.mode_counts, expected.mode_counts);
        assert_eq!(
            model.diagnostics.r_squared_histogram,
            expected.r_squared_histogram
        );
    }
}

#[test]
fn factor_histories_and_anchors_match_bucket_means() {
    for reference in references() {
        let model = reference.calibrate(CovarianceStrategy::FullSampleRepaired);
        let anchor = &model.anchor_state;
        reference.anchors(
            anchor.pc,
            anchor
                .by_level
                .iter()
                .flat_map(|level| level.values.values()),
        );
        let histories = model.factor_histories.as_ref().expect("factor histories");
        assert_eq!(histories.values.len(), reference.case.factors.len());
        for ((id, history), factor) in histories.values.iter().zip(&reference.case.factors) {
            assert_eq!(id.as_str(), factor.id);
            reference.close(history, &factor.history, &factor.id);
        }
    }
}

#[test]
fn the_last_spreads_decompose_into_the_anchor_levels() {
    for reference in references() {
        let inputs = &reference.case.inputs;
        let model = reference.calibrate(CovarianceStrategy::FullSampleRepaired);
        let generic = *inputs.generic_factor.values.last().expect("index values");
        let actual = decompose_levels(&model, &inputs.as_of_spreads, generic, inputs.as_of, None)
            .expect("decomposition");
        assert_eq!(actual.date, inputs.as_of);
        reference.anchors(
            actual.generic,
            actual
                .by_level
                .iter()
                .flat_map(|level| level.values.values()),
        );
        assert_eq!(actual.adder.len(), reference.case.issuers.len());
        assert_eq!(actual.issuers.len(), reference.case.issuers.len());
        for (((id, adder), row), issuer) in actual
            .adder
            .iter()
            .zip(actual.issuers.values())
            .zip(&reference.case.issuers)
        {
            assert_eq!(id.as_str(), issuer.id);
            reference.close(&[*adder], &[issuer.adder], &format!("{id} adder"));
            reference.betas(&row.betas, issuer);
            assert_eq!(row.tags, inputs.issuer_tags.tags[id]);
            assert_eq!(row.folded, [false; 3], "{id}");
            assert_eq!(row.proxy_source, None, "{id}");
            assert_eq!(row.spread_duration, None, "{id}");
        }
    }
}

#[test]
fn full_sample_and_ledoit_wolf_covariances_match_numpy() {
    for reference in references() {
        for (name, strategy) in [
            (
                "full_sample_repaired",
                CovarianceStrategy::FullSampleRepaired,
            ),
            ("ledoit_wolf", CovarianceStrategy::LedoitWolf),
        ] {
            let model = reference.calibrate(strategy);
            let covariance = &model.config.covariance;
            assert_eq!(covariance.factor_ids().len(), reference.case.factors.len());
            for (id, factor) in covariance.factor_ids().iter().zip(&reference.case.factors) {
                assert_eq!(id.as_str(), factor.id);
            }
            reference.close(
                covariance.as_slice(),
                &reference.case.covariance[name],
                &format!("{name} entry"),
            );
            let intensity = model
                .diagnostics
                .covariance
                .as_ref()
                .and_then(|diagnostics| diagnostics.shrinkage_intensity);
            match strategy {
                CovarianceStrategy::LedoitWolf => reference.close(
                    &[intensity.expect("shrinkage intensity")],
                    &[reference.case.shrinkage_intensity],
                    "shrinkage intensity",
                ),
                _ => assert_eq!(intensity, None),
            }
        }
    }
}

/// The same calibrated artifact is loaded by all three hosts. The independent
/// reference uses only the raw spreads in monthly_credit.json.
#[test]
fn canonical_credit_replay_matches_numpy() {
    use finstack_quant_factor::credit::FactorCovarianceForecast;
    use finstack_quant_factor::credit::hierarchy::CreditModelSource;

    #[derive(Deserialize)]
    struct Fixture {
        replay: Replay,
    }

    #[derive(Deserialize)]
    struct Replay {
        issuer_ids: Vec<String>,
        factor_ids: Vec<String>,
        betas: Vec<Vec<f64>>,
        anchors_bp: Vec<f64>,
        quarter_bp2: Vec<f64>,
        beta_abs: f64,
        anchor_abs_bp: f64,
        covariance_abs_bp2: f64,
    }

    fn compare(values: &[f64], reference: &[f64], bound: f64) {
        assert_eq!(values.len(), reference.len());
        for (i, (actual, expected)) in values.iter().zip(reference).enumerate() {
            assert!(
                (actual - expected).abs() <= bound,
                "entry {i}: {actual} vs {expected} within {bound}"
            );
        }
    }

    let fixture: Fixture = serde_json::from_slice(
        &std::fs::read(data_path("models/credit_factor.json")).expect("NumPy credit reference"),
    )
    .expect("typed replay reference");
    let expected = fixture.replay;
    let raw = include_str!(
        "../../../../finstack-quant/factor/tests/data/canonical/credit_factor_model.json"
    );
    let model = CreditFactorModel::from_json(raw).expect("validate and replay");
    assert!(matches!(
        model.source,
        CreditModelSource::CalibratedV1 { .. }
    ));
    assert_eq!(model.issuer_ids(), expected.issuer_ids);
    assert_eq!(model.factor_ids(), expected.factor_ids);
    assert_eq!(model.issuer_betas.len(), expected.betas.len());
    for (row, target) in model.issuer_betas.iter().zip(expected.betas) {
        let betas: Vec<_> = std::iter::once(row.betas.pc)
            .chain(row.betas.levels.iter().copied())
            .collect();
        compare(&betas, &target, expected.beta_abs);
    }
    let anchor = &model.anchor_state;
    let anchors: Vec<_> = std::iter::once(anchor.pc)
        .chain(
            anchor
                .by_level
                .iter()
                .flat_map(|level| level.values.values().copied()),
        )
        .collect();
    compare(&anchors, &expected.anchors_bp, expected.anchor_abs_bp);
    let quarter = FactorCovarianceForecast::new(&model)
        .covariance_at(0.25)
        .expect("quarter");
    compare(
        quarter.as_slice(),
        &expected.quarter_bp2,
        expected.covariance_abs_bp2,
    );

    // Still finite, aligned and in range. Only replay catches this edit.
    let mut edited: serde_json::Value = serde_json::from_str(raw).expect("artifact");
    edited["factor_histories"]["values"]["credit::generic"][0] = serde_json::json!(0.5);
    let error = CreditFactorModel::from_json(&edited.to_string()).expect_err("edited history");
    assert!(
        error
            .to_string()
            .contains("disagrees with its recorded calibration")
    );
}
