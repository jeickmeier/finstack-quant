//! FRTB delta risk charge computation.
//!
//! Two-level aggregation (intra-bucket then inter-bucket) with
//! correlation scenario scaling.

use super::aggregation::{
    inter_bucket, inter_bucket_plus_undiversified, inter_bucket_with, intra_bucket_pairwise,
};
use super::params::{self, commodity, csr, equity, fx, girr};
use super::types::{CorrelationScenario, FrtbRiskClass, FrtbSensitivities};
use crate::aggregation::{equicorrelated_norm, scaled_sum_or_nan};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::currency::Currency;
use std::collections::BTreeMap;

/// Compute the delta risk charge for a single risk class under one
/// correlation scenario.
///
/// Formula (two-level aggregation, MAR21.4-21.6):
///
/// 1. Weighted sensitivity: `WS_k = s_k * RW_k`
/// 2. Intra-bucket: `K_b = sqrt(max(sum_k sum_l rho_kl * WS_k * WS_l, 0))`
/// 3. Inter-bucket standard formula: try
///    `Delta² = sum_b K_b² + sum_{b != c} gamma_bc * S_b * S_c`
///    with uncapped `S_b = sum_k WS_k`. If this is non-negative, take
///    `Delta = sqrt(Delta²)`.
/// 4. Alternative formula (MAR21.6): if `Delta² < 0`, replace every `S_b`
///    with `S_b_capped = max(-K_b, min(S_b, K_b))` and recompute. The
///    alternative value is guaranteed non-negative.
///
/// # Arguments
///
/// * `risk_class` - FRTB risk class to calculate.
/// * `sensitivities` - Bucketed sensitivities using the scale convention
///   documented in [`super::types::FrtbSensitivities`].
/// * `scenario` - Low, medium, or high correlation scenario applied to the
///   prescribed correlation tables.
///
/// # Returns
///
/// The non-negative delta risk charge for `risk_class` under `scenario`.
///
/// # References
///
/// - BCBS FRTB Minimum Capital Requirements: `docs/REFERENCES.md#bcbs-frtb-minimum-capital-requirements`
///
pub(super) fn delta_charge(
    risk_class: FrtbRiskClass,
    sensitivities: &FrtbSensitivities,
    scenario: CorrelationScenario,
) -> f64 {
    match risk_class {
        FrtbRiskClass::Girr => girr_delta(sensitivities, scenario),
        FrtbRiskClass::CsrNonSec => csr_bucketed_delta(
            &sensitivities.csr_nonsec_delta,
            csr::csr_nonsec_risk_weight,
            FrtbRiskClass::CsrNonSec,
            scenario,
        ),
        FrtbRiskClass::CsrSecCtp => csr_bucketed_delta(
            &sensitivities.csr_sec_ctp_delta,
            csr::csr_sec_ctp_risk_weight,
            FrtbRiskClass::CsrSecCtp,
            scenario,
        ),
        FrtbRiskClass::CsrSecNonCtp => csr_bucketed_delta(
            &sensitivities.csr_sec_nonctp_delta,
            csr::csr_sec_nonctp_risk_weight,
            FrtbRiskClass::CsrSecNonCtp,
            scenario,
        ),
        FrtbRiskClass::Equity => equity_delta(sensitivities, scenario),
        FrtbRiskClass::Commodity => csr_bucketed_delta(
            &sensitivities.commodity_delta,
            commodity::commodity_risk_weight,
            FrtbRiskClass::Commodity,
            scenario,
        ),
        FrtbRiskClass::Fx => fx_delta(sensitivities, scenario),
    }
}

// GIRR delta

/// Internal tag discriminating the three kinds of GIRR risk factor.
///
/// Basel assigns separate risk weights and intra-bucket correlations to
/// yield-curve tenors, inflation and cross-currency basis. Modelling
/// them with a single `f64` tenor axis (and sentinel values for the
/// special factors) is fragile; the tag makes the discriminator explicit
/// inside the currency aggregation routine.
#[derive(Debug, Clone, Copy, PartialEq)]
enum GirrFactor<'a> {
    /// A specific yield-curve tenor, expressed in years.
    Tenor(f64, &'a finstack_quant_core::types::CurveId),
    /// The currency's inflation risk factor.
    Inflation,
    /// The currency's cross-currency basis risk factor.
    XccyBasis,
}

fn girr_delta(sens: &FrtbSensitivities, scenario: CorrelationScenario) -> f64 {
    if sens.girr_delta.is_empty()
        && sens.girr_inflation_delta.is_empty()
        && sens.girr_xccy_basis_delta.is_empty()
    {
        return 0.0;
    }

    // Group by currency (bucket = currency for GIRR) in canonical currency order.
    type GirrSortKey<'a> = (u8, &'a str, &'a str);
    type GirrKeyedEntry<'a> = (GirrSortKey<'a>, (f64, GirrFactor<'a>));
    let mut by_currency: BTreeMap<Currency, Vec<GirrKeyedEntry<'_>>> = BTreeMap::new();
    for ((ccy, curve_id, tenor), delta) in &sens.girr_delta {
        let rw = girr_risk_weight(tenor);
        let ws = delta * rw;
        let tenor_years = girr::tenor_to_years(tenor).unwrap_or(f64::NAN);
        by_currency.entry(*ccy).or_default().push((
            (0, curve_id.as_str(), tenor.as_str()),
            (ws, GirrFactor::Tenor(tenor_years, curve_id)),
        ));
    }

    for (ccy, delta) in &sens.girr_inflation_delta {
        let ws = delta * girr::GIRR_INFLATION_RISK_WEIGHT;
        by_currency
            .entry(*ccy)
            .or_default()
            .push(((1, "", ""), (ws, GirrFactor::Inflation)));
    }
    for (ccy, delta) in &sens.girr_xccy_basis_delta {
        let ws = delta * girr::GIRR_XCCY_BASIS_RISK_WEIGHT;
        by_currency
            .entry(*ccy)
            .or_default()
            .push(((2, "", ""), (ws, GirrFactor::XccyBasis)));
    }

    // Intra-bucket aggregation per currency in canonical factor order.
    let bucket_results: Vec<_> = by_currency
        .into_values()
        .map(|mut keyed| {
            keyed.sort_by_key(|(a, _)| *a);
            let entries: Vec<_> = keyed.into_iter().map(|(_, entry)| entry).collect();
            intra_bucket_pairwise(&entries, |&fac_i, &fac_j| {
                intra_girr_correlation(fac_i, fac_j, scenario)
            })
        })
        .collect();

    // Inter-bucket aggregation across currencies.
    let gamma = scenario.scale_correlation(girr::GIRR_INTER_BUCKET_CORRELATION);
    inter_bucket(&bucket_results, gamma)
}

/// Intra-GIRR correlation between two risk factors (MAR21.46-21.49).
fn intra_girr_correlation(
    fac_i: GirrFactor<'_>,
    fac_j: GirrFactor<'_>,
    scenario: CorrelationScenario,
) -> f64 {
    use GirrFactor::{Inflation, Tenor, XccyBasis};
    // FRTB correlation table: each factor pair is listed explicitly per the
    // regulatory text even where values coincide.
    #[allow(clippy::match_same_arms)]
    let base_rho = match (fac_i, fac_j) {
        (Tenor(t_i, curve_i), Tenor(t_j, curve_j)) => {
            let tenor_correlation = girr::girr_tenor_correlation(t_i, t_j);
            if curve_i == curve_j {
                tenor_correlation
            } else {
                tenor_correlation * 0.999
            }
        }
        (Inflation, Inflation) | (XccyBasis, XccyBasis) => 1.0,
        (Inflation, Tenor(..)) | (Tenor(..), Inflation) => girr::GIRR_INFLATION_CORRELATION,
        (XccyBasis, Tenor(..)) | (Tenor(..), XccyBasis) => girr::GIRR_XCCY_BASIS_CORRELATION,
        (Inflation, XccyBasis) | (XccyBasis, Inflation) => girr::GIRR_XCCY_BASIS_CORRELATION,
    };
    scenario.scale_correlation(base_rho)
}

// Equity delta

fn equity_delta(sens: &FrtbSensitivities, scenario: CorrelationScenario) -> f64 {
    let mut buckets = BTreeMap::<u8, Vec<(f64, (&str, bool))>>::new();
    for (repo, map) in [(false, &sens.equity_delta), (true, &sens.equity_repo_delta)] {
        for ((name, bucket), delta) in map {
            let weight = equity::equity_risk_weight(*bucket) / if repo { 100.0 } else { 1.0 };
            buckets
                .entry(*bucket)
                .or_default()
                .push((delta * weight, (name.as_str(), repo)));
        }
    }
    let ids: Vec<_> = buckets.keys().copied().collect();
    let results: Vec<_> = buckets
        .into_iter()
        .map(|(b, mut entries)| {
            entries.sort_by(|a, b| a.1.1.cmp(&b.1.1).then_with(|| a.1.0.cmp(b.1.0)));
            if params::other_bucket(FrtbRiskClass::Equity, b) {
                let abs_ws: Vec<f64> = entries.iter().map(|(w, _)| w.abs()).collect();
                let raw_ws: Vec<f64> = entries.iter().map(|(w, _)| *w).collect();
                (scaled_sum_or_nan(&abs_ws), scaled_sum_or_nan(&raw_ws))
            } else {
                intra_bucket_pairwise(&entries, |(ni, ri), (nj, rj)| {
                    let name_rho = if ni == nj {
                        1.0
                    } else {
                        params::name_correlation(FrtbRiskClass::Equity, b)
                    };
                    scenario.scale_correlation(name_rho * if ri == rj { 1.0 } else { 0.999 })
                })
            }
        })
        .collect();
    inter_bucket_with(&results, |i, j| match (ids.get(i), ids.get(j)) {
        (Some(&bi), Some(&bj)) => {
            scenario.scale_correlation(params::bucket_correlation(FrtbRiskClass::Equity, bi, bj))
        }
        _ => f64::NAN,
    })
}

// FX delta

fn fx_delta(sens: &FrtbSensitivities, scenario: CorrelationScenario) -> f64 {
    if sens.fx_delta.is_empty() {
        return 0.0;
    }

    // FX is a single bucket with a uniform off-diagonal correlation. Sort pairs
    // canonically and use the scaled O(n) equicorrelation norm to avoid both
    // hash-order drift and intermediate `ws * ws` overflow.
    let rho = scenario.scale_correlation(fx::FX_INTER_PAIR_CORRELATION);
    let mut entries: Vec<((Currency, Currency), f64)> =
        sens.fx_delta.iter().map(|(&pair, &d)| (pair, d)).collect();
    entries.sort_by_key(|(pair, _)| *pair);
    let ws: Vec<f64> = entries
        .into_iter()
        .map(|(_, d)| d * fx::FX_DELTA_RISK_WEIGHT)
        .collect();
    equicorrelated_norm(&ws, rho)
}

/// GIRR risk weight lookup by tenor label.
///
/// Unknown labels return NaN; engine validation rejects them first.
fn girr_risk_weight(tenor: &str) -> f64 {
    girr::GIRR_DELTA_RISK_WEIGHTS
        .iter()
        .find(|(label, _)| *label == tenor)
        .map_or(f64::NAN, |(_, weight)| *weight)
}

/// CSR-specific delta aggregation with intra-bucket
/// `rho = rho_name * rho_tenor * rho_basis`.
///
/// Per MAR21.54 (non-sec) and equivalent sections for sec CTP / sec non-CTP:
///
/// ```text
/// rho_kl = rho_name(name_k, name_l)
///        * rho_tenor(tenor_k, tenor_l)
///        * rho_basis(basis_k, basis_l)
/// ```
fn csr_bucketed_delta(
    sensitivities: &FxHashMap<(String, u8, String, String), f64>,
    risk_weight_fn: impl Fn(u8) -> f64,
    class: FrtbRiskClass,
    scenario: CorrelationScenario,
) -> f64 {
    let mut buckets = BTreeMap::<u8, Vec<(f64, (&str, &str, &str))>>::new();
    for ((name, bucket, tenor, basis), delta) in sensitivities {
        buckets.entry(*bucket).or_default().push((
            delta * risk_weight_fn(*bucket),
            (name.as_str(), tenor.as_str(), basis.as_str()),
        ));
    }
    let ids: Vec<_> = buckets.keys().copied().collect();
    let results: Vec<_> = buckets
        .into_iter()
        .map(|(b, mut entries)| {
            entries.sort_by_key(|entry| entry.1);
            if params::other_bucket(class, b) {
                let abs_ws: Vec<f64> = entries.iter().map(|(w, _)| w.abs()).collect();
                let raw_ws: Vec<f64> = entries.iter().map(|(w, _)| *w).collect();
                return (scaled_sum_or_nan(&abs_ws), scaled_sum_or_nan(&raw_ws));
            }
            intra_bucket_pairwise(&entries, |(ni, ti, bi), (nj, tj, bj)| {
                let rn = if ni == nj {
                    1.0
                } else {
                    params::name_correlation(class, b)
                };
                let rt = if ti == tj {
                    1.0
                } else {
                    match class {
                        FrtbRiskClass::Commodity => 0.99,
                        FrtbRiskClass::CsrSecNonCtp => 0.8,
                        _ => 0.65,
                    }
                };
                scenario.scale_correlation(
                    rn * rt
                        * if bi == bj {
                            1.0
                        } else if class == FrtbRiskClass::CsrSecCtp {
                            0.99
                        } else {
                            0.999
                        },
                )
            })
        })
        .collect();
    if class == FrtbRiskClass::CsrSecNonCtp {
        return inter_bucket_plus_undiversified(&ids, &results, |b| params::other_bucket(class, b));
    }
    inter_bucket_with(&results, |i, j| match (ids.get(i), ids.get(j)) {
        (Some(&bi), Some(&bj)) => {
            scenario.scale_correlation(params::bucket_correlation(class, bi, bj))
        }
        _ => f64::NAN,
    })
}
