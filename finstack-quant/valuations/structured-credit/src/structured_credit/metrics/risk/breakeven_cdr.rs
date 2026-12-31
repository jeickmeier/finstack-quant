//! Break-even CDR (break-even constant default rate) for structured-credit
//! tranches.
//!
//! The break-even CDR is the smallest constant annual default rate at which a
//! tranche first takes a principal writedown, holding the deal's prepayment and
//! recovery assumptions fixed. It is the standard credit-underwriting measure of
//! how much collateral default a tranche can absorb before incurring a loss.
//!
//! Tranche writedown is monotonic non-decreasing in CDR, so the crossing is
//! located by bisection on a single deterministic re-projection of the tranche
//! cashflows per CDR.
//!
//! # Assumption
//!
//! The bisection assumes writedown is monotone in CDR. This holds for ordinary
//! sequential/pro-rata structures. It can be violated by turbo or excess-spread
//! mechanisms where a higher CDR diverts more cash to de-lever a tranche and so
//! *reduces* its writedown over part of the range; for such deals the bisection
//! returns one crossing of a possibly non-monotone curve and should be treated
//! as indicative.

use crate::structured_credit::StructuredCredit;
use finstack_quant_cashflows::builder::DefaultModelSpec;
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations_core::instruments::Instrument;

/// Upper bound of the CDR search (100% annual default rate).
const MAX_CDR: f64 = 1.0;

/// Bisection tolerance on the CDR axis (1e-5 = 0.1 bp of CDR).
const CDR_TOL: f64 = 1e-5;

/// Writedown treated as the first dollar of principal loss, as a FRACTION of
/// the tranche's original balance.
///
/// This was an absolute `1.0` in currency units, which means different
/// things at different scales — noise on a ¥10bn tranche, and material on a
/// $2m equity strip, where 1.0 of writedown is a real impairment the search
/// should detect. One basis point of the tranche's own face is scale-free and
/// carries the same economic meaning everywhere.
const WRITEDOWN_EPS_FRACTION: f64 = 1e-4;

/// Typed outcome of a tranche break-even constant default rate (CDR) solve.
#[derive(
    Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum BreakevenCdrOutcome {
    /// Interior crossing in decimal annual default rate (`0.0 < cdr <= 1.0`).
    Cdr {
        /// Break-even constant annual default rate in decimal (e.g. `0.167` = 16.7%).
        cdr: f64,
    },
    /// Tranche incurred no principal writedown above threshold through `upper_bound`.
    LossRemoteAbove {
        /// Upper bound of the searched annual default rate range (decimal).
        upper_bound: f64,
    },
    /// Tranche already exceeds the writedown threshold at zero defaults.
    AlreadyImpaired,
}

impl BreakevenCdrOutcome {
    /// Return the interior break-even CDR when a crossing was bracketed.
    #[must_use]
    pub const fn as_cdr(&self) -> Option<f64> {
        match self {
            Self::Cdr { cdr } => Some(*cdr),
            Self::LossRemoteAbove { .. } | Self::AlreadyImpaired => None,
        }
    }
}

/// Calculate the break-even CDR for a tranche.
///
/// # Arguments
///
/// * `deal` - The structured-credit deal owning the tranche.
/// * `tranche_id` - Identifier of the tranche to solve for.
/// * `market` - Market context for cashflow projection.
/// * `as_of` - Valuation date used to project the tranche waterfall at each
///   probed constant-default-rate assumption.
///
/// # Returns
///
/// A [`BreakevenCdrOutcome`] distinguishing an interior break-even crossing
/// (`Cdr`), a tranche that remains loss-remote across `[0, 1.0]`
/// (`LossRemoteAbove`), and a tranche already impaired at zero defaults
/// (`AlreadyImpaired`).
///
/// # Errors
///
/// Returns an error if the tranche cashflows cannot be projected for a probed
/// CDR.
pub fn tranche_breakeven_cdr(
    deal: &StructuredCredit,
    tranche_id: &str,
    market: &MarketContext,
    as_of: Date,
) -> Result<BreakevenCdrOutcome> {
    deal.validate_for_pricing()?;
    let deal = deal.resolved_for_pricing()?;

    // Scale the "first dollar of loss" threshold to this tranche.
    let original_balance = deal
        .tranches
        .require(tranche_id)?
        .original_balance
        .amount()
        .abs();
    // A zero-face tranche has no meaningful relative threshold; fall back to a
    // currency unit so the search still terminates.
    let writedown_eps = (original_balance * WRITEDOWN_EPS_FRACTION).max(1e-9);

    let writedown = |cdr: f64| -> Result<f64> {
        let mut bumped = deal.clone();
        bumped.credit_model.default_spec = DefaultModelSpec::constant_cdr(cdr)?;
        Ok((bumped)
            .tranche_cashflows(tranche_id, market, as_of)?
            .total_writedown
            .amount())
    };

    // Loss-remote within the search range.
    if writedown(MAX_CDR)? <= writedown_eps {
        return Ok(BreakevenCdrOutcome::LossRemoteAbove {
            upper_bound: MAX_CDR,
        });
    }
    // Already impaired at zero defaults (e.g. pre-existing losses).
    if writedown(0.0)? > writedown_eps {
        return Ok(BreakevenCdrOutcome::AlreadyImpaired);
    }

    // Writedown is monotonic non-decreasing in CDR; bisect the crossing.
    let mut lo = 0.0_f64;
    let mut hi = MAX_CDR;
    while hi - lo > CDR_TOL {
        let mid = 0.5 * (lo + hi);
        if writedown(mid)? > writedown_eps {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    Ok(BreakevenCdrOutcome::Cdr { cdr: hi })
}
