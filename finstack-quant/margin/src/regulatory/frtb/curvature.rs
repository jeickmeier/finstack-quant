//! FRTB curvature risk charge computation.
//!
//! Per MAR21.5 / MAR21.89 the curvature charge is built from signed
//! per-factor shifts `CVR+` and `CVR-` and aggregated with a sign-aware
//! `psi` indicator that prevents gains on one side from offsetting
//! losses on the other.
//!
//! # Algorithm
//!
//! For each risk factor `k`:
//!
//! * `CVR+_k` = loss under an upward shock of the factor, already
//!   adjusted for the delta-hedged component, sign convention "loss is
//!   positive".
//! * `CVR-_k` = loss under a downward shock, same convention.
//!
//! For each bucket `b`:
//!
//! ```text
//! K_b^+ = sqrt( max(0, sum_k max(CVR+_k, 0)^2
//!                        + sum_{k != l} rho_kl * CVR+_k * CVR+_l * psi(CVR+_k, CVR+_l)) )
//! K_b^- = sqrt( ... same with CVR-_k )
//! K_b   = max(K_b^+, K_b^-)
//! ```
//!
//! Whichever direction (+/-) gave the larger `K_b` also dictates the
//! bucket's raw (uncapped) signed sum `S_b = sum_k CVR_k` (breaking ties by
//! larger `K_b`, then larger raw `S_b`, and selecting down on exact equality).
//! Unlike delta and vega, MAR21.5 curvature does not apply a MAR21.6 capped-`S`
//! retry on a negative quadratic; the finite quadratic is floored at zero.
//!
//! Inter-bucket (squaring base correlation `gamma_bc` before scenario scaling
//! per MAR21.100–101, i.e. `gamma_curv = scenario(gamma_bc^2)`):
//!
//! ```text
//! Curvature = sqrt( max(0, sum_b K_b^2
//!                   + sum_{b != c} gamma_curv * S_b * S_c * psi(S_b, S_c)) )
//! ```
//!
//! The `psi` function is `0` when *both* arguments are strictly
//! negative and `1` otherwise, so a pair of bucket-level gains
//! cannot reduce the charge from a separate pair of losses.

use super::aggregation::inter_bucket_plus_undiversified;
use super::params::{self, fx, girr};
use super::types::{CorrelationScenario, FrtbRiskClass, FrtbSensitivities};
use crate::aggregation::{
    floor_zero_preserving_nan, inter_bucket_pairwise, max_or_nan, scaled_sum_or_nan,
};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::currency::Currency;
use std::collections::BTreeMap;

/// Compute the curvature risk charge for a single risk class.
///
/// # Arguments
///
/// * `risk_class` - FRTB risk class to calculate.
/// * `sensitivities` - Curvature inputs as `(CVR_up, CVR_down)` pairs using
///   the loss-positive convention documented in [`super::types::FrtbSensitivities`].
/// * `scenario` - Low, medium, or high correlation scenario applied to the
///   prescribed curvature correlations.
///
/// # Returns
///
/// The non-negative curvature risk charge for `risk_class` under `scenario`.
///
/// # References
///
/// - BCBS FRTB Minimum Capital Requirements: `docs/REFERENCES.md#bcbs-frtb-minimum-capital-requirements`
///
pub(super) fn curvature_charge(
    risk_class: FrtbRiskClass,
    sensitivities: &FrtbSensitivities,
    scenario: CorrelationScenario,
) -> f64 {
    match risk_class {
        FrtbRiskClass::Girr => girr_curvature(sensitivities, scenario),
        FrtbRiskClass::CsrNonSec => {
            generic_curvature_bucketed(&sensitivities.csr_nonsec_curvature, risk_class, scenario)
        }
        FrtbRiskClass::CsrSecCtp => {
            generic_curvature_bucketed(&sensitivities.csr_sec_ctp_curvature, risk_class, scenario)
        }
        FrtbRiskClass::CsrSecNonCtp => generic_curvature_bucketed(
            &sensitivities.csr_sec_nonctp_curvature,
            risk_class,
            scenario,
        ),
        FrtbRiskClass::Equity => {
            generic_curvature_bucketed(&sensitivities.equity_curvature, risk_class, scenario)
        }
        FrtbRiskClass::Commodity => {
            generic_curvature_bucketed(&sensitivities.commodity_curvature, risk_class, scenario)
        }
        FrtbRiskClass::Fx => fx_curvature(sensitivities, scenario),
    }
}

// Per-risk-class drivers

fn girr_curvature(sens: &FrtbSensitivities, scenario: CorrelationScenario) -> f64 {
    if sens.girr_curvature.is_empty() {
        return 0.0;
    }

    // GIRR curvature: one risk factor per currency, so each bucket holds
    // exactly one `(up, down)` pair in canonical currency order.
    let mut keyed: Vec<(Currency, (f64, f64))> = sens
        .girr_curvature
        .iter()
        .map(|(&ccy, &pair)| (ccy, pair))
        .collect();
    keyed.sort_by_key(|(ccy, _)| *ccy);
    let bucket_results: Vec<(f64, f64)> = keyed
        .into_iter()
        .map(|(_, (up, down))| bucket_k_and_s(&[(up, down)], 0.0))
        .collect();

    let gamma = scenario.scale_correlation(girr::GIRR_INTER_BUCKET_CORRELATION.powi(2));
    curvature_inter_bucket(&bucket_results, gamma)
}

fn fx_curvature(sens: &FrtbSensitivities, scenario: CorrelationScenario) -> f64 {
    if sens.fx_curvature.is_empty() {
        return 0.0;
    }
    // MAR21.5 / MAR21.97: one bucket per canonical FX currency pair so each
    // pair selects its up/down shock direction independently before
    // inter-bucket aggregation with scenario(0.60^2).
    let by_pair: BTreeMap<(Currency, Currency), (f64, f64)> = sens
        .fx_curvature
        .iter()
        .map(|(&pair, &cvr)| (pair, cvr))
        .collect();
    let bucket_results: Vec<(f64, f64)> = by_pair
        .into_values()
        .map(|(up, down)| bucket_k_and_s(&[(up, down)], 0.0))
        .collect();
    let gamma = scenario.scale_correlation(fx::FX_INTER_PAIR_CORRELATION.powi(2));
    curvature_inter_bucket(&bucket_results, gamma)
}

// Generic bucketed curvature

fn generic_curvature_bucketed(
    curvatures: &FxHashMap<(String, u8), (f64, f64)>,
    class: FrtbRiskClass,
    scenario: CorrelationScenario,
) -> f64 {
    let mut buckets = BTreeMap::<u8, Vec<(&str, (f64, f64))>>::new();
    for ((name, bucket), pair) in curvatures {
        buckets
            .entry(*bucket)
            .or_default()
            .push((name.as_str(), *pair));
    }
    let ids: Vec<_> = buckets.keys().copied().collect();
    let results: Vec<_> = buckets
        .into_iter()
        .map(|(b, mut keyed)| {
            keyed.sort_by_key(|(a, _)| *a);
            let pairs: Vec<(f64, f64)> = keyed.into_iter().map(|(_, p)| p).collect();
            if params::other_bucket(class, b) {
                let up_terms: Vec<f64> = pairs
                    .iter()
                    .map(|p| floor_zero_preserving_nan(p.0))
                    .collect();
                let down_terms: Vec<f64> = pairs
                    .iter()
                    .map(|p| floor_zero_preserving_nan(p.1))
                    .collect();
                let up = scaled_sum_or_nan(&up_terms);
                let down = scaled_sum_or_nan(&down_terms);
                let best = max_or_nan(up, down);
                return (best, best);
            }
            bucket_k_and_s(
                &pairs,
                scenario.scale_correlation(params::name_correlation(class, b).powi(2)),
            )
        })
        .collect();
    if class == FrtbRiskClass::CsrSecNonCtp {
        return inter_bucket_plus_undiversified(&ids, &results, |b| params::other_bucket(class, b));
    }
    inter_bucket_pairwise(&results, |i, j| {
        match (ids.get(i), ids.get(j), results.get(i), results.get(j)) {
            (Some(&bi), Some(&bj), Some(ri), Some(rj)) => {
                scenario.scale_correlation(params::bucket_correlation(class, bi, bj).powi(2))
                    * psi(ri.1, rj.1)
            }
            _ => f64::NAN,
        }
    })
}

// MAR21.5 helpers

/// Psi indicator per MAR21.5.
///
/// Returns `0` when *both* arguments are strictly negative; returns `1`
/// otherwise, propagating `NaN` if either operand is `NaN`.
#[inline]
fn psi(x: f64, y: f64) -> f64 {
    if x.is_nan() || y.is_nan() {
        f64::NAN
    } else if x < 0.0 && y < 0.0 {
        0.0
    } else {
        1.0
    }
}

/// Compute `(K_b, S_b)` for a curvature bucket.
///
/// `pairs` is the list of `(CVR+, CVR-)` per risk factor. Computes
/// `K_b^+` and `K_b^-` separately, picks the larger, and returns the
/// corresponding direction's uncapped `sum CVR`. On a tie, select the
/// direction with the larger sum, as required by MAR21.5.
fn bucket_k_and_s(pairs: &[(f64, f64)], intra_rho: f64) -> (f64, f64) {
    if pairs.is_empty() {
        return (0.0, 0.0);
    }

    let (k_plus, s_plus_raw) =
        one_side_k(&pairs.iter().map(|p| p.0).collect::<Vec<_>>(), intra_rho);
    let (k_minus, s_minus_raw) =
        one_side_k(&pairs.iter().map(|p| p.1).collect::<Vec<_>>(), intra_rho);

    if !k_plus.is_finite()
        || !k_minus.is_finite()
        || !s_plus_raw.is_finite()
        || !s_minus_raw.is_finite()
    {
        return (f64::NAN, f64::NAN);
    }

    if k_plus
        .total_cmp(&k_minus)
        .then_with(|| s_plus_raw.total_cmp(&s_minus_raw))
        .is_gt()
    {
        (k_plus, s_plus_raw)
    } else {
        (k_minus, s_minus_raw)
    }
}

/// One-sided `K` aggregate:
///
/// ```text
/// K = sqrt( max(0, sum_k max(cvr_k, 0)^2
/// + sum_{k != l} rho * cvr_k * cvr_l * psi(cvr_k, cvr_l)) )
/// ```
///
/// Also returns the raw (uncapped) compensated sum of cvr_k for this side.
fn one_side_k(cvrs: &[f64], rho: f64) -> (f64, f64) {
    let per_factor: Vec<(f64, f64)> = cvrs
        .iter()
        .map(|&c| (floor_zero_preserving_nan(c), c))
        .collect();
    let k = inter_bucket_pairwise(&per_factor, |i, j| match (cvrs.get(i), cvrs.get(j)) {
        (Some(&ci), Some(&cj)) => rho * psi(ci, cj),
        _ => f64::NAN,
    });
    let s = scaled_sum_or_nan(cvrs);
    (k, s)
}

/// Inter-bucket curvature aggregation:
///
/// ```text
/// Curvature = sqrt( max(0, sum_b K_b^2
/// + sum_{b != c} gamma * S_b * S_c * psi(S_b, S_c)) )
/// ```
///
/// `gamma` must already be squared and scenario-scaled
/// (`scenario.scale_correlation(base_gamma.powi(2))`) per MAR21.100–101.
fn curvature_inter_bucket(bucket_results: &[(f64, f64)], gamma: f64) -> f64 {
    inter_bucket_pairwise(bucket_results, |i, j| {
        match (bucket_results.get(i), bucket_results.get(j)) {
            (Some(ri), Some(rj)) => gamma * psi(ri.1, rj.1),
            _ => f64::NAN,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn psi_zero_only_when_both_negative() {
        assert_eq!(psi(-1.0, -2.0), 0.0);
        assert_eq!(psi(-1.0, 2.0), 1.0);
        assert_eq!(psi(1.0, -2.0), 1.0);
        assert_eq!(psi(1.0, 2.0), 1.0);
        // Boundary: one value exactly zero -> psi returns 1 (not both strictly negative)
        assert_eq!(psi(0.0, -2.0), 1.0);
        assert_eq!(psi(-1.0, 0.0), 1.0);
    }

    #[test]
    fn single_factor_bucket_picks_worse_side() {
        // CVR+ = 10 loss, CVR- = 3 loss -> K_b = 10 from + side, S_b = 10.
        let (k, s) = bucket_k_and_s(&[(10.0, 3.0)], 0.0);
        assert!((k - 10.0).abs() < 1e-12);
        assert!((s - 10.0).abs() < 1e-12);

        // Reverse: CVR- is larger.
        let (k, s) = bucket_k_and_s(&[(2.0, 15.0)], 0.0);
        assert!((k - 15.0).abs() < 1e-12);
        assert!((s - 15.0).abs() < 1e-12);
    }

    #[test]
    fn s_b_preserves_raw_sum() {
        let pairs = vec![(10.0, 0.0), (10.0, 0.0)];
        let (k, s) = bucket_k_and_s(&pairs, 0.5);
        let k_expected = 17.320508075688775;
        assert!((k - k_expected).abs() < 1e-10);
        assert_eq!(s, 20.0);
    }

    #[test]
    fn psi_blocks_negative_off_diagonal() {
        // Two factors with CVR = -5 each. Under the plain quadratic the
        // off-diagonal would give 2*rho*25 = 25 (for rho=0.5) which
        // would increase the charge. With psi=0 for both-negative
        // pairs, the off-diagonal drops out and the diagonal
        // max(CVR, 0)^2 = 0 for each, so K = 0.
        let (k, _s) = bucket_k_and_s(&[(-5.0, 0.0), (-5.0, 0.0)], 0.5);
        assert!(
            k.abs() < 1e-12,
            "both-negative CVR+ should contribute 0 to K_b, got {k}"
        );
    }

    #[test]
    fn bucket_returns_sign_of_winning_direction() {
        // Two factors; CVR+ = (8, 6) all positive loss; CVR- = (-1, -2)
        // (gains on down shock). K+ dominates, S_b must be the positive
        // sum (14), not the down-side sum (-3). This is what the
        // inter-bucket psi-blocking relies on.
        let (k, s) = bucket_k_and_s(&[(8.0, -1.0), (6.0, -2.0)], 0.5);
        let k_plus_expected = 12.165525060596439;
        assert!(
            (k - k_plus_expected).abs() < 1e-10,
            "K_b should equal K+ = {k_plus_expected}, got {k}"
        );
        assert_eq!(s, 14.0);
    }

    #[test]
    fn inter_bucket_blocks_both_negative_offsets() {
        // Two buckets with negative S. Under a plain quadratic form they
        // would contribute +gamma^2 * |S1|*|S2| to the sum; under
        // MAR21.5 psi=0 for both-negative, so no contribution.
        let buckets = vec![(5.0, -3.0), (5.0, -4.0)];
        let total = curvature_inter_bucket(&buckets, 0.5);
        // Expected: sqrt(K1^2 + K2^2) because the off-diagonal vanishes.
        let expected = 7.0710678118654755;
        assert!(
            (total - expected).abs() < 1e-10,
            "inter-bucket total = {total}, expected {expected}"
        );
    }

    #[test]
    fn curvature_helpers_propagate_nan_including_negative_nan() {
        assert!(psi(f64::NAN, -1.0).is_nan());
        assert!(psi(-1.0, f64::NAN).is_nan());

        let neg_nan = -f64::NAN;
        let (k1, s1) = bucket_k_and_s(&[(neg_nan, 10.0)], 0.5);
        assert!(k1.is_nan() && s1.is_nan());
        let (k2, s2) = bucket_k_and_s(&[(10.0, f64::NAN)], 0.5);
        assert!(k2.is_nan() && s2.is_nan());

        let mut other_bucket_nan = FxHashMap::default();
        other_bucket_nan.insert(("OTHER".to_string(), 11), (f64::NAN, 10.0));
        assert!(
            generic_curvature_bucketed(
                &other_bucket_nan,
                FrtbRiskClass::Equity,
                CorrelationScenario::Medium
            )
            .is_nan()
        );
    }

    #[test]
    fn fx_curvature_buckets_each_canonical_pair_independently() {
        // Opposite-direction pairs: EUR/USD loses 100 on up shock, USD/JPY loses 100 on down shock.
        // Each pair selects its own winning direction: (K1=100, S1=100), (K2=100, S2=100).
        // gamma = scenario(0.60^2) -> Low 0.27, Med 0.36, High 0.45.
        let mut opposite = FrtbSensitivities::new(Currency::USD);
        opposite
            .add_fx_curvature(Currency::EUR, Currency::USD, 100.0, 0.0)
            .expect("EUR/USD");
        opposite
            .add_fx_curvature(Currency::USD, Currency::JPY, 0.0, 100.0)
            .expect("USD/JPY");

        for (scenario, expected) in [
            (CorrelationScenario::Low, 159.373_774_505_092_29),
            (CorrelationScenario::Medium, 164.924_225_024_706_43),
            (CorrelationScenario::High, 170.293_863_659_264_02),
        ] {
            let actual = curvature_charge(FrtbRiskClass::Fx, &opposite, scenario);
            assert!(
                (actual - expected).abs() < 1e-10,
                "opposite FX pairs ({scenario:?}): expected {expected}, got {actual}"
            );
        }

        // Loss bucket (100, -20) -> (100, 100) + gain bucket (-50, -80) -> (0, -50).
        let mut loss_gain = FrtbSensitivities::new(Currency::USD);
        loss_gain
            .add_fx_curvature(Currency::EUR, Currency::USD, 100.0, -20.0)
            .expect("EUR/USD");
        loss_gain
            .add_fx_curvature(Currency::USD, Currency::JPY, -50.0, -80.0)
            .expect("USD/JPY");
        for (scenario, expected) in [
            (CorrelationScenario::Low, 85.440_037_453_175_31),
            (CorrelationScenario::Medium, 80.0),
            (CorrelationScenario::High, 74.161_984_870_956_63),
        ] {
            let actual = curvature_charge(FrtbRiskClass::Fx, &loss_gain, scenario);
            assert!(
                (actual - expected).abs() < 1e-10,
                "loss+gain FX pairs ({scenario:?}): expected {expected}, got {actual}"
            );
        }

        // Loss bucket + 2 gain buckets: psi(-50, -40) = 0 blocks gain x gain inflation.
        let mut psi_blocked = FrtbSensitivities::new(Currency::USD);
        psi_blocked
            .add_fx_curvature(Currency::EUR, Currency::USD, 100.0, 0.0)
            .expect("EUR/USD");
        psi_blocked
            .add_fx_curvature(Currency::USD, Currency::JPY, -50.0, -80.0)
            .expect("USD/JPY");
        psi_blocked
            .add_fx_curvature(Currency::GBP, Currency::USD, -40.0, -60.0)
            .expect("GBP/USD");
        for (scenario, expected) in [
            (CorrelationScenario::Low, 71.693_793_315_739_68),
            (CorrelationScenario::Medium, 59.329_587_896_765_3),
            (CorrelationScenario::High, 43.588_989_435_406_74),
        ] {
            let actual = curvature_charge(FrtbRiskClass::Fx, &psi_blocked, scenario);
            assert!(
                (actual - expected).abs() < 1e-10,
                "loss+2gain FX pairs ({scenario:?}): expected {expected}, got {actual}"
            );
        }

        // Negative quadratic floors at 0.0 (no capped-S retry per MAR21.5).
        let mut floored = FrtbSensitivities::new(Currency::USD);
        floored
            .add_fx_curvature(Currency::EUR, Currency::USD, 100.0, 0.0)
            .expect("EUR/USD");
        floored
            .add_fx_curvature(Currency::USD, Currency::JPY, -500.0, -600.0)
            .expect("USD/JPY");
        for scenario in [
            CorrelationScenario::Low,
            CorrelationScenario::Medium,
            CorrelationScenario::High,
        ] {
            assert_eq!(curvature_charge(FrtbRiskClass::Fx, &floored, scenario), 0.0);
        }
    }

    #[test]
    fn fx_curvature_propagates_nan_and_is_insertion_order_deterministic() {
        let mut nan_sens = FrtbSensitivities::new(Currency::USD);
        nan_sens
            .fx_curvature
            .insert((Currency::EUR, Currency::USD), (f64::NAN, 10.0));
        nan_sens
            .fx_curvature
            .insert((Currency::USD, Currency::JPY), (50.0, 0.0));
        assert!(
            curvature_charge(FrtbRiskClass::Fx, &nan_sens, CorrelationScenario::Medium).is_nan()
        );

        let mut fwd = FrtbSensitivities::new(Currency::USD);
        fwd.add_fx_curvature(Currency::EUR, Currency::USD, 100.0, 0.0)
            .expect("EUR/USD");
        fwd.add_fx_curvature(Currency::USD, Currency::JPY, 0.0, 100.0)
            .expect("USD/JPY");
        fwd.add_fx_curvature(Currency::GBP, Currency::USD, -40.0, -60.0)
            .expect("GBP/USD");

        let mut rev = FrtbSensitivities::new(Currency::USD);
        rev.add_fx_curvature(Currency::GBP, Currency::USD, -40.0, -60.0)
            .expect("GBP/USD");
        rev.add_fx_curvature(Currency::USD, Currency::JPY, 0.0, 100.0)
            .expect("USD/JPY");
        rev.add_fx_curvature(Currency::EUR, Currency::USD, 100.0, 0.0)
            .expect("EUR/USD");

        assert_eq!(
            curvature_charge(FrtbRiskClass::Fx, &fwd, CorrelationScenario::Medium).to_bits(),
            curvature_charge(FrtbRiskClass::Fx, &rev, CorrelationScenario::Medium).to_bits(),
        );
    }
}
