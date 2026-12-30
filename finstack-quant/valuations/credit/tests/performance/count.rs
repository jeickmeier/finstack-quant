//! Independent conditional references and routing controls for equal exposures.

use super::*;
use finstack_quant_core::market_data::term_structures::{
    BaseCorrelationCurve, CreditIndexData, HazardCurve,
};
use std::sync::Arc;
use time::macros::date;

fn count_pmf(probabilities: &[f64]) -> Vec<f64> {
    let mut pmf = vec![f64::NAN; probabilities.len() + 1];
    default_count_pmf(&mut pmf, probabilities.iter().copied().map(Ok))
        .expect("valid probabilities");
    pmf
}

#[derive(serde::Deserialize)]
struct CountCase {
    probabilities: Vec<f64>,
    pmf: Vec<f64>,
}
#[derive(serde::Deserialize)]
struct CountReference {
    cases: Vec<CountCase>,
    endpoints: Vec<CountCase>,
    wing_marginals: BTreeMap<String, Vec<f64>>,
}

fn count_reference() -> CountReference {
    serde_json::from_str(include_str!("../fixtures/tranche_count_reference.json"))
        .expect("offline polynomial coefficients")
}

#[derive(serde::Deserialize)]
struct DistributionReference {
    conditional: Vec<ConditionalCase>,
    cohorts: Vec<f64>,
    caps: Vec<[f64; 3]>,
}

#[derive(serde::Deserialize)]
struct ConditionalCase {
    n: usize,
    rho: f64,
    z: f64,
    pmf: Vec<f64>,
}

fn reference() -> DistributionReference {
    serde_json::from_str(include_str!("../fixtures/tranche_distribution.json"))
        .expect("offline finite-pool reference")
}

fn assert_distribution(probabilities: &[f64], expected: &[f64]) {
    let pmf = count_pmf(probabilities);
    assert!(pmf.iter().all(|p| p.is_finite() && *p >= 0.0));
    assert_eq!(pmf.len(), expected.len());
    for (actual, expected) in pmf.iter().zip(expected) {
        assert!((actual - expected).abs() < 1e-12, "{actual} != {expected}");
    }
}

#[test]
fn default_count_full_distributions_and_reused_endpoint_buffers() {
    let pins = count_reference();
    assert_eq!(pins.cases.len(), 9);
    for (case, n) in pins.cases.iter().zip([0, 1, 10, 16, 17, 18, 50, 125, 2235]) {
        assert_eq!(case.probabilities.len(), n);
        assert_distribution(&case.probabilities, &case.pmf);
    }
    let mut scratch = vec![f64::NAN; 19];
    assert_eq!(pins.endpoints.len(), 4);
    for case in pins.endpoints {
        default_count_pmf(&mut scratch, case.probabilities.into_iter().map(Ok))
            .expect("valid probabilities");
        assert_eq!(scratch, case.pmf);
    }
}

#[test]
fn default_count_matches_subsets_at_transition_sizes_and_correlation_wings() {
    let pricer = CdsTranchePricer::new();
    let cases = reference().conditional;
    let marginals = count_reference().wing_marginals;
    assert_eq!(cases.len(), 7);
    for ConditionalCase { n, rho, z, pmf } in cases {
        let correlation = pricer.smooth_correlation_boundary(rho);
        let marginal_pds = &marginals[&n.to_string()];
        assert_eq!(marginal_pds.len(), n);
        let probabilities: Vec<_> = marginal_pds
            .iter()
            .map(|&marginal| {
                let threshold = pricer
                    .copula_spec
                    .prepare_marginal(marginal)
                    .expect("valid marginal probability");
                pricer
                    .copula()
                    .conditional_default_prob_prepared(threshold, &[z], correlation)
                    .expect("valid copula inputs")
            })
            .collect();
        assert_distribution(&probabilities, &pmf);
    }
}

#[test]
fn default_count_matches_two_independent_binomial_cohorts() {
    let probabilities: Vec<_> = std::iter::repeat_n(0.03, 60)
        .chain(std::iter::repeat_n(0.72, 65))
        .collect();
    assert_distribution(&probabilities, &reference().cohorts);
}

#[test]
fn count_caps_match_contractual_subsets_at_kinks_and_recovery_endpoints() {
    let probabilities = [0.01, 0.09, 0.17, 0.25, 0.33, 0.41, 0.49, 0.57, 0.65, 0.73];
    let pmf = count_pmf(&probabilities);
    // The accepted explicit total is 1 + 5e-10, so normalizing would change
    // the contractual amounts. Both endpoint recoveries are also exercised.
    let weight = 0.100_000_000_05;
    let caps = reference().caps;
    assert_eq!(caps.len(), 17);
    for [exposure, cap, expected] in caps {
        let actual = count_expectation(&pmf, weight, exposure, PoolPayoff::Cap(cap))
            .expect("finite capped expectation");
        assert!((actual - expected).abs() < 1e-13);
    }
    let actual = count_expectation(&pmf, weight, 0.6, PoolPayoff::Cap(2.0))
        .expect("finite capped expectation");
    assert!((actual - 0.222_000_000_111).abs() < 1e-14);
    assert!(
        (actual - 0.222).abs() > 1e-11,
        "normalization lost contractual weight"
    );
}

#[test]
fn count_route_requires_exact_positive_contractual_exposures() {
    assert!(equal_positive_exposures(&[0.5, 0.5], &[0.4, 0.4]));
    assert!(equal_positive_exposures(&[0.5 + 2e-10; 2], &[0.4; 2]));
    assert!(!equal_positive_exposures(
        &[0.5 - 5e-12, 0.5 + 5e-12],
        &[0.4, 0.4]
    ));
    assert!(!equal_positive_exposures(
        &[0.5, 0.5],
        &[0.4 - 5e-12, 0.4 + 5e-12]
    ));
    assert!(!equal_positive_exposures(&[0.0, 0.0], &[0.4, 0.4]));
    assert!(!equal_positive_exposures(&[], &[]));
}

#[test]
fn count_storage_work_and_overflow_are_preflighted() {
    assert_eq!(checked_count_points(0).expect("empty PMF"), 1);
    assert_eq!(checked_count_points(2235).expect("within work cap"), 2236);
    assert!(checked_count_points(2236).is_err());
    assert!(checked_count_points(MAX_GRID_POINTS).is_err());
    assert!(checked_count_points(usize::MAX).is_err());
}

fn index(survival: &[f64], weights: &[f64], recoveries: &[f64]) -> Result<CreditIndexData> {
    if weights.len() != survival.len() || recoveries.len() != survival.len() {
        return Err(finstack_quant_core::Error::Validation(
            "incomplete test inputs".into(),
        ));
    }
    let curves: Vec<_> = survival
        .iter()
        .enumerate()
        .map(|(i, &sp)| {
            let curve = HazardCurve::from_survival_probs(
                format!("COUNT-HZ-{i}"),
                date!(2025 - 01 - 01),
                &[(1.0, sp)],
                0.4,
                finstack_quant_core::dates::DayCount::Act365F,
            )?;
            Ok((format!("NAME-{i:05}"), Arc::new(curve)))
        })
        .collect::<Result<_>>()?;
    CreditIndexData::builder()
        .index_credit_curve(Arc::clone(&curves[0].1))
        .base_correlation_curve(Arc::new(
            BaseCorrelationCurve::builder("COUNT-BC")
                .knots([(3.0, 0.25), (100.0, 0.25)])
                .build()?,
        ))
        .named(curves.into_iter().enumerate().map(|(i, (id, curve))| {
            (
                id,
                finstack_quant_core::market_data::term_structures::CreditMember {
                    curve,
                    recovery_rate: recoveries[i],
                    weight: weights[i],
                },
            )
        }))
        .build()
}

fn capped(index: &CreditIndexData, exposure: PoolExposure) -> f64 {
    CdsTranchePricer::new()
        .calculate_equity_tranche_capped(100.0, 0.25, index, date!(2026 - 01 - 01), exposure)
        .expect("capped expectation")
}

#[test]
fn count_pricing_preserves_explicit_common_weight_and_zero_weight_exclusion() {
    let survival = [0.95, 0.4];
    let normal = index(&survival, &[0.5; 2], &[0.4; 2]).expect("normal weights");
    let actual_weight = 0.5_f64.next_up();
    let explicit = index(&survival, &[actual_weight; 2], &[0.4; 2]).expect("one-ulp total");
    assert_eq!(
        explicit
            .get_issuer_weight("NAME-00000")
            .expect("named member"),
        actual_weight
    );
    let mut padded_survival = vec![0.95, 0.4];
    padded_survival.extend(std::iter::repeat_n(0.1, 16));
    let mut padded_weights = vec![actual_weight; 2];
    padded_weights.extend(std::iter::repeat_n(0.0, 16));
    let mut padded_recoveries = vec![0.4, 0.4];
    padded_recoveries.extend(std::iter::repeat_n(0.8, 16));
    let padded =
        index(&padded_survival, &padded_weights, &padded_recoveries).expect("zero weights");
    let reversed = index(&[0.4, 0.95], &[0.5; 2], &[0.4; 2]).expect("reordered law");
    // Mean PD 32.5%, recovery 40%. These caps do not bind.
    for (exposure, expected) in [(PoolExposure::Loss, 0.195), (PoolExposure::Recovery, 0.13)] {
        let baseline = capped(&normal, exposure);
        assert!((baseline - expected).abs() < 1e-13);
        let actual = capped(&explicit, exposure);
        assert!((actual - baseline).abs() < 1e-13);
        assert_eq!(capped(&padded, exposure), actual);
        assert!((capped(&reversed, exposure) - baseline).abs() < 1e-13);
    }
}

#[test]
fn full_pool_preserves_each_authored_pd_even_below_the_old_homogeneity_tolerance() {
    let data = index(&[0.9, 0.899_999_999_5], &[0.5; 2], &[0.4; 2]).expect("pool");
    // Equal names with mean PD 0.10000000025 at 40% recovery.
    for (exposure, expected) in [
        (PoolExposure::Loss, 0.060_000_000_15),
        (PoolExposure::Recovery, 0.040_000_000_1),
    ] {
        assert!((capped(&data, exposure) - expected).abs() < 1e-15);
    }
}

#[test]
fn count_candidate_preserves_invalid_input_and_old_work_rejections() {
    let valid = index(&[0.95, 0.4], &[0.5; 2], &[0.4; 2]).expect("valid pool");
    assert!(valid.to_builder().named([]).build().is_err());
    for weights in [
        vec![0.0, 0.0],
        vec![0.5 + 2e-10; 2],
        vec![-0.1, 1.1],
        vec![f64::NAN, 0.5],
        vec![f64::INFINITY, 0.5],
    ] {
        assert!(index(&[0.95, 0.4], &weights, &[0.4; 2]).is_err());
    }
    let survival: Vec<_> = (0..3000)
        .map(|i| if i % 2 == 0 { 0.95 } else { 0.4 })
        .collect();
    let large = index(
        &survival,
        &[0.000_333_333_333_333_333_3; 3000],
        &[0.4; 3000],
    )
    .expect("large pool");
    let error = CdsTranchePricer::new()
        .calculate_equity_tranche_capped(
            7.0,
            0.25,
            &large,
            date!(2026 - 01 - 01),
            PoolExposure::Loss,
        )
        .expect_err("old grid resource preflight remains required");
    assert!(error.to_string().contains("issuer-grid visits"));
    // Zero exposure previously used one grid point, so the count route must
    // not impose its quadratic work limit on this cheap endpoint case.
    for (recovery, exposure) in [(0.0, PoolExposure::Recovery), (1.0, PoolExposure::Loss)] {
        let zero_exposure = large
            .to_builder()
            .named(large.members().unwrap().iter().map(|(id, m)| {
                (
                    id.clone(),
                    finstack_quant_core::market_data::term_structures::CreditMember {
                        recovery_rate: recovery,
                        ..m.clone()
                    },
                )
            }))
            .build()
            .expect("zero-exposure pool");
        assert_eq!(capped(&zero_exposure, exposure), 0.0);
    }
}
