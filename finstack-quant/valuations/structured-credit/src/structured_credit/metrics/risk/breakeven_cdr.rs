//! Break-even CDR (break-even constant default rate) for structured-credit
//! tranches (Record 21 item 6).
//!
//! Applies a constant annual CDR to deal-fallback exposures while preserving
//! authoritative asset overrides, measures incremental post-cut tranche
//! principal credit loss (strictly above an explicit native-currency `Money`
//! threshold), and bisects on an explicit authored CDR interval `[min_cdr, max_cdr]`
//! within an explicit coordinate tolerance and iteration budget.

use crate::structured_credit::StructuredCredit;
use finstack_quant_cashflows::builder::DefaultModelSpec;
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use serde::{Deserialize, Serialize};

/// Explicit configuration for a tranche break-even CDR solve (Record 21 item 6).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BreakevenCdrConfig {
    /// Native-currency incremental post-cut principal credit-loss threshold.
    /// Breach occurs when incremental writedown is strictly greater than this
    /// amount.
    pub loss_threshold: Money,
    /// Lower bound of the searched annual decimal CDR interval (in `[0, 1]`).
    pub min_cdr: f64,
    /// Upper bound of the searched annual decimal CDR interval (in `(min_cdr, 1]`).
    pub max_cdr: f64,
    /// Positive stopping width on the annual decimal CDR bracket (`hi - lo <= tolerance`).
    pub tolerance: f64,
    /// Maximum number of bisection steps permitted.
    pub max_iterations: usize,
}

impl BreakevenCdrConfig {
    /// Validate the break-even CDR search configuration against the deal currency.
    ///
    /// # Arguments
    ///
    /// * `expected_currency` - Native currency of the target tranche.
    ///
    /// # Errors
    ///
    /// Returns `Error::CurrencyMismatch` if `loss_threshold` currency differs,
    /// or `Error::Validation` when bounds, threshold, tolerance, or iteration
    /// budget violate their domain.
    pub fn validate(
        &self,
        expected_currency: finstack_quant_core::currency::Currency,
    ) -> Result<()> {
        if self.loss_threshold.currency() != expected_currency {
            return Err(finstack_quant_core::Error::CurrencyMismatch {
                expected: expected_currency,
                actual: self.loss_threshold.currency(),
            });
        }
        if !self.loss_threshold.amount().is_finite() || self.loss_threshold.amount() < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "breakeven CDR loss_threshold ({}) must be finite and non-negative",
                self.loss_threshold.amount()
            )));
        }
        if !self.min_cdr.is_finite()
            || !self.max_cdr.is_finite()
            || self.min_cdr < 0.0
            || self.max_cdr > 1.0
            || self.min_cdr >= self.max_cdr
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "breakeven CDR interval [{}, {}] must satisfy 0 <= min_cdr < max_cdr <= 1",
                self.min_cdr, self.max_cdr
            )));
        }
        if !self.tolerance.is_finite() || self.tolerance <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "breakeven CDR tolerance ({}) must be finite and positive",
                self.tolerance
            )));
        }
        if self.max_iterations == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "breakeven CDR max_iterations must be positive".into(),
            ));
        }
        Ok(())
    }
}

/// Typed outcome of a tranche break-even constant default rate (CDR) solve.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum BreakevenCdrOutcome {
    /// Interior crossing bracketed within `[safe_cdr, breached_cdr]`.
    Cdr {
        /// Breached upper endpoint (`breached_cdr`) in annual decimal CDR.
        cdr: f64,
        /// Highest probed safe CDR where loss `<= loss_threshold`.
        safe_cdr: f64,
        /// Lowest probed breached CDR where loss `> loss_threshold`.
        breached_cdr: f64,
    },
    /// Tranche incurred no principal writedown above threshold through `upper_bound`.
    LossRemoteAbove {
        /// Upper bound of the searched annual default rate range (decimal).
        upper_bound: f64,
    },
    /// Tranche already exceeds `loss_threshold` at `lower_bound`.
    AlreadyImpaired {
        /// Lower bound of the searched annual default rate range (decimal).
        lower_bound: f64,
    },
}

impl BreakevenCdrOutcome {
    /// Return the breached upper endpoint when a crossing was bracketed.
    #[must_use]
    pub const fn as_cdr(&self) -> Option<f64> {
        match self {
            Self::Cdr { cdr, .. } => Some(*cdr),
            Self::LossRemoteAbove { .. } | Self::AlreadyImpaired { .. } => None,
        }
    }
}

/// Calculate the break-even CDR for a tranche under an explicit
/// [`BreakevenCdrConfig`].
///
/// # Arguments
///
/// * `deal` - The structured-credit deal owning the tranche.
/// * `tranche_id` - Identifier of the tranche to solve for.
/// * `market` - Market context for cashflow projection.
/// * `as_of` - Valuation date cut; only incremental post-cut writedowns
///   (`date >= as_of`) are counted against `config.loss_threshold`.
/// * `config` - Explicit loss threshold, CDR interval, tolerance, and iteration
///   budget.
///
/// # Returns
///
/// A [`BreakevenCdrOutcome`] distinguishing a bracketed crossing (`Cdr` with
/// both `safe_cdr` and `breached_cdr`), no breach up to `config.max_cdr`
/// (`LossRemoteAbove`), and breach already at `config.min_cdr` (`AlreadyImpaired`).
///
/// # Errors
///
/// Returns an error if the deal or configuration fails validation, the tranche
/// is missing, or cashflow projection fails at any probed CDR.
pub fn tranche_breakeven_cdr(
    deal: &StructuredCredit,
    tranche_id: &str,
    market: &MarketContext,
    as_of: Date,
    config: &BreakevenCdrConfig,
) -> Result<BreakevenCdrOutcome> {
    deal.validate_for_pricing()?;
    let deal = deal.resolved_for_pricing()?;
    let currency = deal
        .tranches
        .require(tranche_id)?
        .original_balance
        .currency();
    config.validate(currency)?;

    let threshold = config.loss_threshold.amount();
    let writedown = |cdr: f64| -> Result<f64> {
        let mut bumped = deal.clone();
        bumped.credit_model.default_spec = DefaultModelSpec::constant_cdr(cdr)?;
        let flows = bumped.tranche_cashflows(tranche_id, market, as_of)?;
        // Measure incremental post-cut credit writedowns on the accepted ledger.
        let post_cut: f64 = flows
            .writedown_flows
            .iter()
            .filter(|(date, _)| *date >= as_of)
            .map(|(_, amt)| amt.amount())
            .sum();
        Ok(post_cut)
    };

    if writedown(config.min_cdr)? > threshold {
        return Ok(BreakevenCdrOutcome::AlreadyImpaired {
            lower_bound: config.min_cdr,
        });
    }
    if writedown(config.max_cdr)? <= threshold {
        return Ok(BreakevenCdrOutcome::LossRemoteAbove {
            upper_bound: config.max_cdr,
        });
    }

    let mut lo = config.min_cdr;
    let mut hi = config.max_cdr;
    let mut iterations = 0usize;
    while hi - lo > config.tolerance && iterations < config.max_iterations {
        let mid = 0.5 * (lo + hi);
        if writedown(mid)? > threshold {
            hi = mid;
        } else {
            lo = mid;
        }
        iterations += 1;
    }
    Ok(BreakevenCdrOutcome::Cdr {
        cdr: hi,
        safe_cdr: lo,
        breached_cdr: hi,
    })
}
