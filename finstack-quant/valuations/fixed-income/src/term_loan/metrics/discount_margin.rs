//! Discount Margin for floating-rate term loans.
//!
//! Definition (Fabozzi; Bloomberg YAS convention): the discount margin is the
//! constant additive spread (decimal, e.g. `0.025` = 250 bp) over the loan's
//! **discount curve** such that the PV of the loan's projected cashflows —
//! projected at the **contractual margin**, with step-ups, PIK, DDTL draws,
//! amortization, and fees exactly as contracted — equals the observed dirty
//! market price. PV is strictly **decreasing** in DM, so a loan quoted below
//! par solves to a DM above its contractual margin, and vice versa. On a flat,
//! consistent curve where the discount curve equals the projection index
//! curve, a loan priced at par has DM equal to its contractual margin.
//!
//! # Implementation
//!
//! - Cashflows are generated **unchanged** by the full-fidelity term-loan
//!   engine (DDTL draw timing, amortization, PIK capitalization, sweeps,
//!   covenant margin step-ups) at the contractual margin.
//! - Each flow is then re-discounted with the DM added to the
//!   periodically-compounded zero rate derived from the loan's discount
//!   curve — the same mechanics as the bond Z-spread/DM path (see
//!   `Compounding::spread_discount_factor` and the FRN `price_from_dm`). This keeps the
//!   term-loan DM methodologically identical to the FRN DM.
//! - Because this is a **curve DM** (a spread over the loan's *discount*
//!   curve), any basis between the discount curve and the projection index
//!   curve is included in the solved DM.

use super::irr_helpers::{assumed_exit, cached_full_schedule, target_price_from_quote_or_model};
use crate::loan_quotes::{
    DEFAULT_DM_PRICE_TOLERANCE, DiscountMarginSolveControls, discount_margin_bracket,
    solve_discount_margin,
};
use crate::term_loan::TermLoan;
use crate::term_loan::pricing::TermLoanDiscountingPricer;
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::dates::Date;
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// Discount margin of a floating-rate loan to maturity, or to an assumed par
/// repayment.
///
/// Both use the same quote, curve, compounding and solve; only the cash
/// differs. The assumed repayment uses the exit of the horizon yields: the exact
/// date `N` years after settlement, unavailable when it is after maturity.
pub(crate) struct DiscountMarginCalculator {
    /// Assumed life in years from settlement, or `None` for maturity.
    pub(crate) years: Option<i32>,
}

impl MetricCalculator for DiscountMarginCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let target = quoted_target(context)?;
        margin_at_price(context, self.years, target)
    }
}

/// Settlement dirty price the margin solves against from an explicit clean quote.
///
/// # Errors
///
/// Returns a validation error for a fixed-rate loan or when
/// `quoted_clean_price_pct` is absent (unquoted loans cannot self-target model PV).
fn quoted_target(context: &mut MetricContext) -> Result<f64> {
    let as_of = context.as_of;
    let schedule = cached_full_schedule(context)?;
    let loan: &TermLoan = context.instrument_as()?;
    require_floating(loan)?;
    let quotes = &loan.instrument_pricing_overrides.market_quotes;
    if quotes.quoted_clean_price_pct.is_none() {
        return Err(Error::Validation(
            "a discount margin requires quoted_clean_price_pct (unquoted loans cannot self-target model PV)"
                .to_string(),
        ));
    }
    let price = target_price_from_quote_or_model(
        loan,
        &schedule,
        &context.curves,
        as_of,
        context.base_value,
    )?;
    Ok(price.amount())
}

fn require_floating(loan: &TermLoan) -> Result<()> {
    match &loan.rate {
        RateSpec::Floating(_) => Ok(()),
        RateSpec::Fixed { .. } => Err(Error::Validation(
            "a discount margin is only defined for floating-rate loans".to_string(),
        )),
    }
}

/// Margin over the discount curve at which the loan's cash is worth `target`
/// at settlement, solved via the hardened Rec 06 §3 bracketed solver with
/// monotonicity admission and no contractual-margin root guess (Rec 09 §4).
///
/// # Arguments
///
/// * `context` - Metric context holding the loan and its curves.
/// * `years` - Assumed life in years from settlement, or `None` for maturity.
/// * `target` - Settlement dirty price in the loan currency.
fn margin_at_price(context: &mut MetricContext, years: Option<i32>, target: f64) -> Result<f64> {
    let as_of = context.as_of;
    let schedule = cached_full_schedule(context)?;
    let loan: &TermLoan = context.instrument_as()?;
    require_floating(loan)?;

    // The loan's unchanged contractual cash (coupons at the contractual margin
    // including step-ups; PIK and pre-settlement flows excluded), built once
    // and repriced at each margin.
    let (settlement, flows) = TermLoanDiscountingPricer::pricing_flows(loan, &schedule, as_of)?;
    let mut flows: Vec<(Date, f64)> = flows
        .iter()
        .map(|(date, amount)| (*date, amount.amount()))
        .collect();
    if let Some(years) = years {
        let (exit, redemption) = assumed_exit(loan, &schedule, as_of, years)?;
        flows.retain(|(date, _)| *date <= exit);
        flows.push((exit, redemption.amount()));
    }

    let curve = context
        .curves
        .get_discount(loan.discount_curve_id.as_str())?;
    let compounding = loan.quote_compounding;
    let (lower, upper) = discount_margin_bracket(&flows, settlement, curve.as_ref(), compounding)?;
    solve_discount_margin(
        &flows,
        settlement,
        curve.as_ref(),
        compounding,
        target,
        DiscountMarginSolveControls {
            lower,
            upper,
            spread_tolerance: 1e-12,
            max_iterations: 100,
            price_tolerance: DEFAULT_DM_PRICE_TOLERANCE,
        },
    )
}
