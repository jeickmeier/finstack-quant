//! ABS-specific metrics (speed, delinquency, excess spread, credit enhancement).

use finstack_quant_core::math::units::BASIS_POINTS_PER_UNIT;
use finstack_quant_core::math::units::DECIMAL_TO_PERCENT;
use finstack_quant_valuations_core::metrics::MetricContext;
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;

/// ABS delinquency rate: the pool's delinquent balance (every
/// `PoolAsset::delinquency_buckets` entry) as a percent of the total pool
/// balance at the valuation date.
pub(crate) struct AbsDelinquencyCalculator;

impl finstack_quant_valuations_core::metrics::MetricCalculator for AbsDelinquencyCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let abs =
            crate::structured_credit::metrics::metric_deal(context)?.resolved_for_pricing()?;
        let total_balance = abs.pool.total_balance()?;
        if total_balance.amount() <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "abs_delinquency requires a positive total pool balance".to_string(),
            ));
        }
        let delinquent: f64 = abs
            .pool
            .assets
            .iter()
            .filter_map(|asset| asset.delinquency_buckets.as_ref())
            .flat_map(|buckets| buckets.iter().map(|m| m.amount()))
            .sum();
        Ok(delinquent / total_balance.amount() * DECIMAL_TO_PERCENT)
    }
}

/// Static excess spread of a card master trust, in percent per annum:
/// portfolio yield less the balance-weighted debt coupon (over the whole
/// investor interest), the servicing fee and the annual charge-off rate.
/// Requires `credit_model.card`; floating coupons resolve on the valuation
/// date's market.
pub(crate) struct AbsExcessSpreadCalculator;

impl finstack_quant_valuations_core::metrics::MetricCalculator for AbsExcessSpreadCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let abs =
            crate::structured_credit::metrics::metric_deal(context)?.resolved_for_pricing()?;
        let Some(card) = abs.credit_model.card else {
            return Err(finstack_quant_core::Error::Validation(
                "abs_excess_spread requires credit_model.card (a card portfolio model)".to_string(),
            ));
        };
        let pool = abs.pool.total_balance()?.amount();
        if pool <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "abs_excess_spread requires a positive total pool balance".to_string(),
            ));
        }
        let mut weighted_coupon = 0.0;
        for tranche in &abs.tranches.tranches {
            if tranche.seniority == TrancheSeniority::Equity {
                continue;
            }
            // The static annual coupon uses the next configured coupon interval
            // to express a projected curve quote on the tranche's accrual basis.
            let end = tranche.frequency.add_to_date(
                context.as_of,
                None,
                finstack_quant_core::dates::BusinessDayConvention::Unadjusted,
            )?;
            let rate = tranche
                .coupon
                .get_rate(tranche.term_request(
                    context.as_of,
                    end,
                    context.as_of,
                    Some(&context.curves),
                )?)?
                .as_f64();
            weighted_coupon += rate * tranche.current_balance.amount();
        }
        let servicing = abs
            .fees
            .as_ref()
            .map_or(0.0, |fees| fees.servicing_fee_bp / BASIS_POINTS_PER_UNIT);
        let excess =
            card.portfolio_yield - weighted_coupon / pool - servicing - card.charge_off_rate;
        Ok(excess * DECIMAL_TO_PERCENT)
    }
}

/// Monthly principal payment rate of a card master trust, in percent of the
/// receivables balance per month. Requires `credit_model.card`.
pub(crate) struct AbsPaymentRateCalculator;

impl finstack_quant_valuations_core::metrics::MetricCalculator for AbsPaymentRateCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let abs =
            crate::structured_credit::metrics::metric_deal(context)?.resolved_for_pricing()?;
        let Some(card) = abs.credit_model.card else {
            return Err(finstack_quant_core::Error::Validation(
                "abs_payment_rate requires credit_model.card (a card portfolio model)".to_string(),
            ));
        };
        Ok(card.monthly_payment_rate * DECIMAL_TO_PERCENT)
    }
}

/// ABS Charge-Off Rate calculator: cumulative defaults divided by fixed
/// original investor par (`pool.original_balance`), in percent.
pub(crate) struct AbsChargeOffCalculator;

impl finstack_quant_valuations_core::metrics::MetricCalculator for AbsChargeOffCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let abs =
            crate::structured_credit::metrics::metric_deal(context)?.resolved_for_pricing()?;

        let original_par = abs.pool.original_balance.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "abs_charge_off requires explicit fixed pool.original_balance".to_string(),
            )
        })?;
        if original_par.amount() <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "abs_charge_off requires positive pool.original_balance".to_string(),
            ));
        }
        Ok(abs.pool.cumulative_defaults.amount() / original_par.amount() * DECIMAL_TO_PERCENT)
    }
}

/// Current senior credit enhancement as a percent of collateral value.
/// Performing par, outstanding recovery claims and funded cash accounts support
/// the current senior note balance; future excess-spread income is not capital.
pub(crate) struct AbsCreditEnhancementCalculator;

impl finstack_quant_valuations_core::metrics::MetricCalculator for AbsCreditEnhancementCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let abs =
            crate::structured_credit::metrics::metric_deal(context)?.resolved_for_pricing()?;
        let pool = &abs.pool;
        let mut collateral = pool
            .performing_balance()?
            .checked_add(pool.collection_account)?
            .checked_add(pool.reserve_account)?
            .checked_add(pool.excess_spread_account)?;
        for asset in &pool.assets {
            if asset.defaulted
                && let Some(recovery) = asset.recovery_amount
            {
                collateral = collateral.checked_add(recovery)?;
            }
        }
        let senior = abs
            .tranches
            .tranches
            .iter()
            .min_by_key(|tranche| tranche.payment_priority);
        match senior {
            Some(tranche) if collateral.amount() > 0.0 => Ok((collateral.amount()
                - tranche.current_balance.amount())
                / collateral.amount()
                * DECIMAL_TO_PERCENT),
            _ => Err(finstack_quant_core::Error::Validation(
                "abs_credit_enhancement requires a senior tranche and positive collateral value"
                    .to_string(),
            )),
        }
    }
}
