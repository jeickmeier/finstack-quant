//! Core ratio certificate worksheet v1, shared by native and wasm32 tests.
//!
//! Each case repeats its cycle to the declared count. Inputs are binary64
//! observations and an already periodic hurdle, both in decimal units, plus
//! the exact supplied multiplier. These dimensionless ratios have no dates.
//!
//! Independent preparation with CPython 3.14.9. Fraction decoded the binary
//! inputs and evaluated centered sums exactly. For every case the weighted
//! sum of pairwise squared differences divided by count agreed exactly.
//! Perfect-square numerators and denominators of the squared ratio yielded
//! rational singletons. Otherwise integer square root gave adjacent dyadics
//! with 160 fractional bits relative to the root's binary exponent. Squaring
//! checked strict enclosure and both endpoints rounded to the same word.
//! A second calculation with Decimal at 800 digits verified that word and
//! every nonsingleton enclosure. No reference calculation runs in the test.

use finstack_quant_core::Error;
use finstack_quant_core::math::stats::{ScaledRatioOutcome, excess_risk_ratio_with_error};
use serde::Deserialize;
use std::collections::BTreeSet;

#[cfg(not(target_arch = "wasm32"))]
use finstack_quant_test_utils::assert::{contains, contains_eps};
#[cfg(target_arch = "wasm32")]
#[path = "../../../test-utils/src/assert/contains.rs"]
mod interval;
#[cfg(target_arch = "wasm32")]
use interval::{contains, contains_eps};

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Certificate {
    Absent,
    Zero,
    Positive,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    cycle: Vec<String>,
    count: usize,
    reference: String,
    sample: bool,
    multiplier: String,
    nearest: String,
    certificate: Certificate,
    lo: String,
    hi: String,
}

fn decode(word: &str) -> f64 {
    assert_eq!(word.len(), 16);
    assert!(word.bytes().all(|b| b.is_ascii_hexdigit()));
    let value = f64::from_bits(u64::from_str_radix(word, 16).unwrap());
    assert!(value.is_finite());
    value
}

fn check_case(case: Case) {
    let id = &case.id;
    assert!(!case.cycle.is_empty() && case.count >= case.cycle.len());
    let cycle: Vec<_> = case.cycle.iter().map(|x| decode(x)).collect();
    let xs: Vec<_> = cycle.into_iter().cycle().take(case.count).collect();
    let (outcome, bound) = excess_risk_ratio_with_error(
        &xs,
        decode(&case.reference),
        case.sample,
        decode(&case.multiplier),
    )
    .unwrap_or_else(|e| panic!("{id}: {e}"));
    let ScaledRatioOutcome::Finite(center) = outcome else {
        panic!("{id}: unexpected {outcome:?}");
    };
    let nearest = decode(&case.nearest);
    assert_eq!(center.classify(), nearest.classify(), "{id}");
    assert_eq!(
        center.is_sign_negative(),
        nearest.is_sign_negative(),
        "{id}"
    );
    // Eight adjacent words allow for rounding the mean, dispersion and
    // final operations of these well-conditioned examples (< 2e-15 relative).
    // Special classes must match exactly, including the sign of zero.
    let max_ulps = if nearest.is_normal() { 8 } else { 0 };
    assert!(
        center.to_bits().abs_diff(nearest.to_bits()) <= max_ulps,
        "{id}: {center:?}, expected {nearest:?}"
    );
    // Retain the original 140-digit Decimal targets and limits. The
    // independently prepared nearest words in v1 agree in all four cases.
    match id.as_str() {
        "width-sample-65535" | "width-sample-65536" | "width-sample-65537" => {
            assert!((center - nearest).abs() < 1e-16);
        }
        "near-cancellation-sample" => {
            assert!((center - nearest).abs() < 1e-33);
            assert!(bound.is_some_and(|error| error > 0.0 && error < 1e-33));
        }
        _ => {}
    }
    let radius = match case.certificate {
        Certificate::Absent => {
            assert!(bound.is_none(), "{id}: {bound:?}");
            return;
        }
        Certificate::Zero => {
            assert_eq!(bound.map(f64::to_bits), Some(0), "{id}");
            0.0
        }
        Certificate::Positive => {
            let radius = bound.unwrap_or_else(|| panic!("{id}: missing certificate"));
            assert!(radius.is_finite() && radius > 0.0, "{id}: {radius:?}");
            radius
        }
    };
    assert!(
        contains(center, radius, &case.lo, &case.hi),
        "{id}: {center:?} ± {radius:?} misses [{}, {}]",
        case.lo,
        case.hi
    );
    // Neighbors around the 1e-6 cancellation trigger with scaled SD 1/2.
    // Only the reconstructed branch eliminates the additive mean term.
    match id.as_str() {
        "threshold-below" | "threshold-equal" => assert!(radius < 6e-21),
        "threshold-above" => assert!(radius > 8e-16),
        _ => {}
    }
}

fn check_exclusions() {
    use ScaledRatioOutcome::{Insufficient, ZeroDispersion};
    let ratio = excess_risk_ratio_with_error;
    assert_eq!(ratio(&[], 0., false, 1.).unwrap(), (Insufficient, None));
    assert_eq!(ratio(&[2.], 0., true, 1.).unwrap(), (Insufficient, None));
    for (reference, numerator_sign) in [(1., 1), (2., 0), (3., -1)] {
        assert_eq!(
            ratio(&[2., 2.], reference, true, 0.).unwrap(),
            (ZeroDispersion { numerator_sign }, None)
        );
    }
    assert!(matches!(
        ratio(&[f64::NAN], 0., true, 0.),
        Err(Error::Input(_))
    ));
    assert!(matches!(
        ratio(&[], f64::INFINITY, false, 1.),
        Err(Error::Input(_))
    ));
    for multiplier in [-1., f64::INFINITY, f64::NAN] {
        assert!(matches!(
            ratio(&[], 0., true, multiplier),
            Err(Error::Validation(_))
        ));
    }
    // Population dispersion is exactly one. Both nonzero results lie
    // outside the representable interval (the first ties to zero).
    for (reference, multiplier) in [(0.5, f64::from_bits(1)), (2., f64::MAX)] {
        assert!(matches!(
            ratio(&[-1., 1.], reference, false, multiplier),
            Err(Error::Internal(_))
        ));
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
pub(super) fn check_certificates() {
    let fixture = include_str!("ratio_certificates_v1.json");
    assert_eq!(
        finstack_quant_core::canonical::content_hash(&fixture).unwrap(),
        "sha256:eeee1ac8866ae0e8e5f4783fd0f12849ba505c4e65e9bf9383195294883466f1"
    );
    let cases: Vec<Case> = serde_json::from_str(fixture).unwrap();
    assert_eq!(cases.len(), 36);
    let mut seen = BTreeSet::new();
    for case in cases {
        assert!(!case.id.is_empty() && seen.insert(case.id.clone()));
        check_case(case);
    }
    check_exclusions();
    // Exactly halfway from one to its successor. Shrinking the radius by a
    // single step must fail, even though this midpoint rounds to one.
    let midpoint = "9007199254740993/9007199254740992";
    assert!(contains_eps(1., 0.5, true, "1", midpoint));
    assert!(!contains_eps(1., 0.49, true, "1", midpoint));
    assert!(contains(1., 1., "0", "1"));
    assert!(!contains(1., f64::INFINITY, "0", "1"));
    assert!(contains(
        1.,
        f64::from_bits(0x3ca0_0000_0000_0000),
        "1",
        midpoint
    ));
    assert!(!contains(
        1.,
        f64::from_bits(0x3c9f_ffff_ffff_ffff),
        "1",
        midpoint
    ));
}
