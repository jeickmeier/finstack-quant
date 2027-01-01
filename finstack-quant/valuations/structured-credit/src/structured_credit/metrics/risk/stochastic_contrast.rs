//! Matched stochastic risk contrasts for structured-credit tranches
//! (Record 21 item 8).
//!
//! Prices a base and shocked deal/market pair using identical independent
//! estimator groups, matched logical Philox draws, and antithetic leg
//! averaging within each group before computing paired differences and their
//! standard error.

use crate::structured_credit::StructuredCredit;
use crate::structured_credit::pricing::stochastic::pricer::{
    StochasticPricer, StochasticPricerConfig,
};
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations_core::results::structured_credit::StructuredCreditPricingMode;
use serde::{Deserialize, Serialize};

/// Paired Monte Carlo contrast between a base and shocked structured-credit
/// tranche valuation (Record 21 item 8).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StochasticContrastResult {
    /// Currency of the tranche present values and contrast.
    pub currency: Currency,
    /// Mean base tranche present value across independent groups.
    pub base_pv: f64,
    /// Mean shocked tranche present value across independent groups.
    pub shocked_pv: f64,
    /// Mean paired difference `shocked_pv - base_pv` across independent groups.
    pub diff: f64,
    /// Standard error of the paired difference across independent groups.
    pub diff_std_error: f64,
    /// Number of independent Monte Carlo groups averaged.
    pub num_groups: usize,
    /// Whether antithetic legs were averaged inside each group before pairing.
    pub antithetic: bool,
}

/// Evaluate a matched-draw stochastic PV contrast `shocked - base` for one
/// tranche across identical independent Monte Carlo groups (Record 21 item 8).
///
/// Both deals must select matching Monte Carlo group count, antithetic flag,
/// and explicit seed policy so logical draw streams align across the contrast.
///
/// # Arguments
///
/// * `base_deal` - Base structured-credit deal configured for Monte Carlo pricing.
/// * `base_market` - Market context for the base valuation.
/// * `shocked_deal` - Shocked structured-credit deal with matching MC mode and seed.
/// * `shocked_market` - Market context for the shocked valuation.
/// * `tranche_id` - Identifier of the tranche present in both deals.
/// * `as_of` - Valuation date for both runs.
///
/// # Errors
///
/// Returns `Error::Validation` when either deal is not configured for Monte
/// Carlo pricing, when their independent group counts, antithetic flags, seeds,
/// or tranche currencies differ, or when pricing fails.
pub fn stochastic_tranche_contrast(
    base_deal: &StructuredCredit,
    base_market: &MarketContext,
    shocked_deal: &StructuredCredit,
    shocked_market: &MarketContext,
    tranche_id: &str,
    as_of: Date,
) -> Result<StochasticContrastResult> {
    let base_currency = base_deal
        .tranches
        .require(tranche_id)?
        .original_balance
        .currency();
    let shocked_currency = shocked_deal
        .tranches
        .require(tranche_id)?
        .original_balance
        .currency();
    if base_currency != shocked_currency {
        return Err(finstack_quant_core::Error::CurrencyMismatch {
            expected: base_currency,
            actual: shocked_currency,
        });
    }

    let base_mode = base_deal.resolve_mc_mode(None, None)?;
    let shocked_mode = shocked_deal.resolve_mc_mode(None, None)?;
    let (
        StructuredCreditPricingMode::MonteCarlo {
            num_paths: base_groups,
            antithetic: base_anti,
        },
        StructuredCreditPricingMode::MonteCarlo {
            num_paths: shocked_groups,
            antithetic: shocked_anti,
        },
    ) = (&base_mode, &shocked_mode);
    let (base_groups, base_anti, shocked_groups, shocked_anti) =
        (*base_groups, *base_anti, *shocked_groups, *shocked_anti);

    if base_groups != shocked_groups || base_anti != shocked_anti {
        return Err(finstack_quant_core::Error::Validation(format!(
            "stochastic_tranche_contrast requires aligned MC groups and antithetic pairing: \
             base=({base_groups}, antithetic={base_anti}) vs shocked=({shocked_groups}, antithetic={shocked_anti})"
        )));
    }

    let base_resolved = base_deal.resolved_for_pricing()?;
    let shocked_resolved = shocked_deal.resolved_for_pricing()?;
    let base_tree = base_resolved.build_scenario_tree_config(as_of)?;
    let shocked_tree = shocked_resolved.build_scenario_tree_config(as_of)?;
    if base_tree.seed != shocked_tree.seed {
        return Err(finstack_quant_core::Error::Validation(format!(
            "stochastic_tranche_contrast requires identical explicit seeds: base={} vs shocked={}",
            base_tree.seed, shocked_tree.seed
        )));
    }

    let base_disc = base_market.get_discount(base_deal.discount_curve_id.as_str())?;
    let shocked_disc = shocked_market.get_discount(shocked_deal.discount_curve_id.as_str())?;
    let mut base_cfg = StochasticPricerConfig::new(as_of, base_disc, base_tree, base_mode);
    base_cfg.include_same_day_cashflows = base_deal.include_same_day_cashflows;
    base_cfg.compute_draw_spread_attribution = false;
    let mut shocked_cfg =
        StochasticPricerConfig::new(as_of, shocked_disc, shocked_tree, shocked_mode);
    shocked_cfg.include_same_day_cashflows = shocked_deal.include_same_day_cashflows;
    shocked_cfg.compute_draw_spread_attribution = false;

    let base_pvs = StochasticPricer::new(base_cfg).monte_carlo_group_tranche_pvs(
        &base_resolved,
        base_market,
        tranche_id,
        base_groups,
        base_anti,
    )?;
    let shocked_pvs = StochasticPricer::new(shocked_cfg).monte_carlo_group_tranche_pvs(
        &shocked_resolved,
        shocked_market,
        tranche_id,
        shocked_groups,
        shocked_anti,
    )?;

    if base_pvs.len() != shocked_pvs.len() || base_pvs.len() < 2 {
        return Err(finstack_quant_core::Error::Validation(
            "stochastic_tranche_contrast group vectors misaligned".into(),
        ));
    }

    let n = base_pvs.len() as f64;
    let base_mean =
        finstack_quant_core::math::summation::neumaier_sum(base_pvs.iter().copied())? / n;
    let shocked_mean =
        finstack_quant_core::math::summation::neumaier_sum(shocked_pvs.iter().copied())? / n;
    let diffs: Vec<f64> = base_pvs
        .iter()
        .zip(&shocked_pvs)
        .map(|(b, s)| s - b)
        .collect();
    let diff_mean = finstack_quant_core::math::summation::neumaier_sum(diffs.iter().copied())? / n;
    let sum_sq = finstack_quant_core::math::summation::neumaier_sum(
        diffs.iter().map(|d| (d - diff_mean).powi(2)),
    )?;
    let variance = sum_sq / (n - 1.0);
    let diff_std_error = (variance / n).sqrt();

    Ok(StochasticContrastResult {
        currency: base_currency,
        base_pv: base_mean,
        shocked_pv: shocked_mean,
        diff: diff_mean,
        diff_std_error,
        num_groups: base_groups,
        antithetic: base_anti,
    })
}
