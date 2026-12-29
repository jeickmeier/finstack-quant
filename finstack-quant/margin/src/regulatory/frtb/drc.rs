//! Default Risk Charge (DRC) computation.
//!
//! DRC captures jump-to-default risk for credit and equity positions
//! that delta/vega/curvature cannot model. It is NOT subject to
//! correlation scenarios.

use super::types::{DrcPosition, DrcSector, DrcSeniority};
use crate::aggregation::{canonical_scaled_sum, floor_zero_preserving_nan, min_or_nan};
use finstack_quant_core::math::summation::scaled_sum;
use std::collections::BTreeMap;

/// Prescribed DRC risk weights by rating bucket.
///
/// Source: Basel Framework MAR22.24 (FRTB Standardised Approach, DRC for
/// non-securitisations). Unrated exposures receive the BB-equivalent 15%
/// weight, and defaulted exposures receive 100%.
pub(super) const DRC_RISK_WEIGHTS: &[(u8, f64)] = &[
    (1, 0.005), // AAA
    (2, 0.02),  // AA
    (3, 0.03),  // A
    (4, 0.06),  // BBB
    (5, 0.15),  // BB
    (6, 0.30),  // B
    (7, 0.50),  // CCC
    (8, 0.15),  // Unrated
    (9, 1.00),  // Defaulted
];

/// LGD assumptions by seniority.
pub(super) const DRC_LGD: &[(DrcSeniority, f64)] = &[
    (DrcSeniority::CoveredBond, 0.25),
    (DrcSeniority::SeniorUnsecured, 0.75),
    (DrcSeniority::Subordinated, 1.00),
    (DrcSeniority::Equity, 1.00),
];

fn drc_overflow_error() -> finstack_quant_core::Error {
    finstack_quant_core::Error::Validation(
        "FRTB DRC calculation overflowed to non-finite value".into(),
    )
}

/// Compute the Default Risk Charge (MAR22.20-22.24).
///
/// Aggregates jump-to-default risk bucket-by-bucket (bucket = sector per
/// MAR22.5). Within each bucket:
///
/// 1. Gross JTD per position, with the MAR22.9 sign-preserving floor on
///    `LGD * notional + P&L`.
/// 2. Net JTD per obligor (long/short offset within issuer).
/// 3. Weighted long / short sums:
///    `WtS_long_b  = sum_k max(0, netJTD_k) * RW_k`
///    `WtS_short_b = sum_k min(0, netJTD_k) * RW_k`  (negative)
/// 4. Bucket hedge-benefit ratio, computed on **unweighted** net JTD per
///    MAR22.23. This captures how much of the short offset Basel allows
///    against the bucket's long exposure:
///    `HBR_b = sum_k max(0, netJTD_k) /
///             (sum_k max(0, netJTD_k) + sum_k |min(0, netJTD_k)|)`
/// 5. Per-bucket DRC:
///    `DRC_b = max(WtS_long_b - HBR_b * |WtS_short_b|, 0)`
///
/// Total DRC is the simple sum of per-bucket charges — there is no
/// further netting between buckets per MAR22.23.
///
/// # Arguments
///
/// * `positions` - Trading-book jump-to-default positions with signed JTD
///   notionals, rating buckets, sector buckets, seniority, and P&L adjustment.
///
/// # Returns
///
/// The total default risk charge. Returns `0.0` for an empty position set.
///
/// # Errors
///
/// Returns a validation error if any position is invalid, an obligor has
/// conflicting sector/rating assignments, or any intermediate sum overflows
/// to a non-finite value.
///
/// # References
///
/// - BCBS FRTB Minimum Capital Requirements: `docs/REFERENCES.md#bcbs-frtb-minimum-capital-requirements`
///
pub(super) fn drc_charge(positions: &[DrcPosition]) -> finstack_quant_core::Result<f64> {
    struct Obligor {
        sector: DrcSector,
        rating: u8,
        longs: [Vec<f64>; 4],
        shorts: [Vec<f64>; 4],
    }
    let mut obligors = BTreeMap::<&str, Obligor>::new();
    for pos in positions {
        pos.validate()?;
        let rank = match pos.seniority {
            DrcSeniority::CoveredBond => 0,
            DrcSeniority::SeniorUnsecured => 1,
            DrcSeniority::Subordinated => 2,
            DrcSeniority::Equity => 3,
        };
        let entry = obligors.entry(&pos.issuer).or_insert_with(|| Obligor {
            sector: pos.sector,
            rating: pos.rating_bucket,
            longs: [Vec::new(), Vec::new(), Vec::new(), Vec::new()],
            shorts: [Vec::new(), Vec::new(), Vec::new(), Vec::new()],
        });
        if entry.sector != pos.sector || entry.rating != pos.rating_bucket {
            return Err(finstack_quant_core::Error::Validation(
                "DRC obligor must have one bucket and rating assignment".into(),
            ));
        }
        let raw = drc_lgd(pos.seniority) * pos.jtd_amount + pos.pnl_adjustment;
        if !raw.is_finite() {
            return Err(drc_overflow_error());
        }
        let maturity = pos.maturity_years.clamp(0.25, 1.0);
        if pos.jtd_amount > 0.0 {
            let contrib = floor_zero_preserving_nan(raw) * maturity;
            if !contrib.is_finite() {
                return Err(drc_overflow_error());
            }
            entry.longs[rank].push(contrib);
        } else if pos.jtd_amount < 0.0 {
            let contrib = floor_zero_preserving_nan(-raw) * maturity;
            if !contrib.is_finite() {
                return Err(drc_overflow_error());
            }
            entry.shorts[rank].push(contrib);
        }
    }
    // Rank grows toward junior claims. Shorts can offset only equally senior
    // or more senior longs. Consume the most constrained longs first.
    let mut buckets = BTreeMap::<DrcSector, [Vec<f64>; 4]>::new();
    for entry in obligors.values_mut() {
        let mut longs = [0.0; 4];
        let mut shorts = [0.0; 4];
        for r in 0..4 {
            longs[r] =
                canonical_scaled_sum(&mut entry.longs[r]).map_err(|_| drc_overflow_error())?;
            shorts[r] =
                canonical_scaled_sum(&mut entry.shorts[r]).map_err(|_| drc_overflow_error())?;
        }
        for long_rank in (0..4).rev() {
            for short in shorts.iter_mut().skip(long_rank) {
                let offset = min_or_nan(longs[long_rank], *short);
                if !offset.is_finite() {
                    return Err(drc_overflow_error());
                }
                longs[long_rank] -= offset;
                *short -= offset;
            }
        }
        let long = scaled_sum(&longs).map_err(|_| drc_overflow_error())?;
        let short = scaled_sum(&shorts).map_err(|_| drc_overflow_error())?;
        let rw = drc_risk_weight(entry.rating);
        let w_long = long * rw;
        let w_short = short * rw;
        if !rw.is_finite() || !w_long.is_finite() || !w_short.is_finite() {
            return Err(drc_overflow_error());
        }
        let bucket = buckets
            .entry(entry.sector)
            .or_insert_with(|| [Vec::new(), Vec::new(), Vec::new(), Vec::new()]);
        bucket[0].push(long);
        bucket[1].push(short);
        bucket[2].push(w_long);
        bucket[3].push(w_short);
    }

    let mut bucket_charges = Vec::with_capacity(buckets.len());
    for b in buckets.values() {
        let b0 = scaled_sum(&b[0]).map_err(|_| drc_overflow_error())?;
        let b1 = scaled_sum(&b[1]).map_err(|_| drc_overflow_error())?;
        let b2 = scaled_sum(&b[2]).map_err(|_| drc_overflow_error())?;
        let b3 = scaled_sum(&b[3]).map_err(|_| drc_overflow_error())?;
        let denom = b0 + b1;
        if !denom.is_finite() {
            return Err(drc_overflow_error());
        }
        let hbr = if denom > 0.0 { b0 / denom } else { 0.0 };
        if !hbr.is_finite() {
            return Err(drc_overflow_error());
        }
        let charge = floor_zero_preserving_nan(b2 - hbr * b3);
        if !charge.is_finite() {
            return Err(drc_overflow_error());
        }
        bucket_charges.push(charge);
    }
    scaled_sum(&bucket_charges).map_err(|_| drc_overflow_error())
}

/// Look up DRC risk weight by rating bucket.
///
/// Unknown buckets return NaN; the canonical position validator rejects them.
fn drc_risk_weight(rating_bucket: u8) -> f64 {
    DRC_RISK_WEIGHTS
        .iter()
        .find(|(bucket, _)| *bucket == rating_bucket)
        .map_or(f64::NAN, |(_, weight)| *weight)
}

/// Look up LGD by seniority.
///
/// All supported seniorities have a prescribed value; no default is invented.
fn drc_lgd(seniority: DrcSeniority) -> f64 {
    DRC_LGD
        .iter()
        .find(|(kind, _)| *kind == seniority)
        .map_or(f64::NAN, |(_, lgd)| *lgd)
}
