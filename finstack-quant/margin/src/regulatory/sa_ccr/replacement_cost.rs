//! SA-CCR replacement cost computation.
//!
//! RC differs for margined vs. unmargined netting sets.

use super::types::{SaCcrNettingSetConfig, SaCcrTrade};
use crate::aggregation::{
    canonical_scaled_sum_or_nan, floor_zero_preserving_nan, max_or_nan, scaled_sum_or_nan,
};

/// Compute replacement cost for a netting set (BCBS 279 paragraph 135).
///
/// In this codebase `config.collateral` represents the net variation margin
/// (VM) held, excluding NICA, and `config.nica` is the net independent
/// collateral amount held separately. The Basel formula uses total recognized
/// adjusted collateral `C = VM + NICA`, which this kernel forms by adding
/// `config.nica` to `config.collateral`.
///
/// Unmargined:
///   `RC = max(V - C, 0)` with `C = VM + NICA`
///
/// Margined:
///   `RC = max(V - C, TH + MTA - NICA, 0)` with `C = VM + NICA`
///   The second term captures the minimum possible exposure given the
///   margin agreement mechanics, and it subtracts NICA (not the full C)
///   because NICA is already offsetting the threshold.
///
/// # Arguments
///
/// * `config` - Netting-set collateral and margin-agreement terms.
/// * `trades` - Derivative trades whose current MtM values form `V`.
///
/// # Returns
///
/// Non-negative replacement cost for the netting set, or `f64::NAN` if any
/// input or intermediate sum overflows to a non-finite value.
///
/// # References
///
/// - BCBS 279 SA-CCR: `docs/REFERENCES.md#bcbs-279-saccr`
pub(super) fn replacement_cost(config: &SaCcrNettingSetConfig, trades: &[SaCcrTrade]) -> f64 {
    let mut terms = Vec::with_capacity(trades.len() + 2);
    terms.extend(trades.iter().map(|t| t.mtm));
    terms.push(-config.collateral);
    terms.push(-config.nica);
    let v_minus_c = canonical_scaled_sum_or_nan(&mut terms);

    if config.is_margined {
        let margin_term = scaled_sum_or_nan(&[config.threshold, config.mta, -config.nica]);
        max_or_nan(
            floor_zero_preserving_nan(v_minus_c),
            floor_zero_preserving_nan(margin_term),
        )
    } else {
        floor_zero_preserving_nan(v_minus_c)
    }
}
