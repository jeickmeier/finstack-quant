//! CMBS-specific metrics (LTV, DSCR).

use crate::structured_credit::pricing::simulation_engine::period_helpers::project_term_index;
use crate::structured_credit::types::pool::require_reset_lag;
use crate::structured_credit::utils::amortization::{
    level_payment_per_unit, remaining_schedule_periods,
};
use crate::structured_credit::{DealType, PoolAsset};
use finstack_quant_core::dates::{Date, DateExt};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::units::BASIS_POINTS_PER_UNIT;
use finstack_quant_valuations_core::metrics::MetricContext;

/// Debt service per annum of one loan on its live terms as of `as_of`: the
/// coupon resolved through the market's forward curves for a floating row
/// (index plus spread, floored), interest only while the loan is inside its
/// interest-only window or is not amortizing, otherwise the level payment
/// over the remaining schedule (`contractual_payment` when supplied), at
/// the deal's payment frequency.
fn loan_debt_service(
    asset: &PoolAsset,
    closing_date: Date,
    as_of: Date,
    months_per_period: u32,
    calendar_id: Option<&str>,
    market: &MarketContext,
) -> finstack_quant_core::Result<f64> {
    // A floating coupon is the index projected from the curve at `as_of`
    // (floored) plus the spread; a fixed coupon is the stored rate.
    let coupon = match asset.forward_curve_id.as_deref() {
        Some(index) => {
            let curve = market.get_forward(index)?;
            // Project the index as it would fix at `as_of`, for the coupon
            // period starting one reset lag later on the index's publication calendar.
            let reset_lag_days = require_reset_lag(asset.id.as_str(), asset.reset_lag_days)?;
            let cal_id =
                finstack_quant_cashflows::builder::index_fixing_calendar_id(index, calendar_id)?;
            let calendar = finstack_quant_core::dates::calendar_by_id_strict(cal_id)?;
            let accrual_start = as_of.add_business_days(reset_lag_days, calendar)?;
            let projected =
                project_term_index(curve.as_ref(), as_of, accrual_start, asset.day_count)?;
            let floored = asset.index_floor_bp.map_or(projected, |floor_bp| {
                projected.max(floor_bp / BASIS_POINTS_PER_UNIT)
            });
            floored + asset.spread_bp.unwrap_or(0.0) / BASIS_POINTS_PER_UNIT
        }
        None => asset.rate,
    };
    let periods_per_year = 12.0 / f64::from(months_per_period.max(1));
    let origination = asset.acquisition_date.unwrap_or(closing_date);
    let age_months = if origination < as_of {
        origination.months_until(as_of)?
    } else {
        0
    };
    let interest_only =
        !asset.asset_type.is_amortizing() || asset.io_months.is_some_and(|io| age_months < io);
    if let Some(payment) = asset.contractual_payment.filter(|_| !interest_only) {
        return Ok(payment.amount() * periods_per_year);
    }
    if interest_only {
        return Ok(asset.balance.amount() * coupon.max(0.0));
    }
    let months_to_maturity = if as_of < asset.maturity {
        as_of.months_until(asset.maturity)?
    } else {
        0
    };
    let periods = remaining_schedule_periods(
        age_months,
        asset.amortization_term_months,
        months_to_maturity,
        months_per_period,
    );
    let period_rate = coupon * f64::from(months_per_period.max(1)) / 12.0;
    let payment = asset.balance.amount() * level_payment_per_unit(period_rate, f64::from(periods));
    Ok(payment * periods_per_year)
}

/// CMBS DSCR calculator
pub(crate) struct CmbsDscrCalculator;

impl CmbsDscrCalculator {
    /// Create a new DSCR calculator.
    pub(crate) fn new() -> Self {
        Self
    }
}

impl Default for CmbsDscrCalculator {
    fn default() -> Self {
        Self::new()
    }
}

impl finstack_quant_valuations_core::metrics::MetricCalculator for CmbsDscrCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let cmbs =
            crate::structured_credit::metrics::metric_deal(context)?.resolved_for_pricing()?;

        if cmbs.deal_type != DealType::Cmbs {
            return Err(finstack_quant_core::Error::Validation(
                "CMBS DSCR metric requires a CMBS deal".to_string(),
            ));
        }

        // Pool DSCR: loan-level NOI over debt service on each loan's live
        // terms (floating coupons through the market's curves, level payments
        // over the remaining schedule, interest only inside an interest-only
        // window), annualized. Defaulted loans are excluded.
        let months_per_period = cmbs.frequency.months().unwrap_or(12).max(1);
        let mut pool_noi = 0.0_f64;
        let mut pool_debt_service = 0.0_f64;
        let mut currency = None;
        for asset in &cmbs.pool.assets {
            if asset.defaulted || asset.balance.amount() <= 0.0 {
                continue;
            }
            let noi = asset.noi.ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "CMBS DSCR requires explicit pool.assets[].noi on performing loan '{}'",
                    asset.id
                ))
            })?;
            match currency {
                None => currency = Some(noi.currency()),
                Some(existing) if existing != noi.currency() => {
                    return Err(finstack_quant_core::Error::CurrencyMismatch {
                        expected: existing,
                        actual: noi.currency(),
                    });
                }
                Some(_) => {}
            }
            pool_noi += noi.amount();
            pool_debt_service += loan_debt_service(
                asset,
                cmbs.closing_date,
                context.as_of,
                months_per_period,
                cmbs.calendar_id.as_deref(),
                &context.curves,
            )?;
        }
        if currency.is_none() {
            return Err(finstack_quant_core::Error::Validation(
                "CMBS DSCR requires pool.assets[].noi on at least one performing loan".to_string(),
            ));
        }
        if !pool_debt_service.is_finite() || pool_debt_service <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "CMBS DSCR requires positive loan debt service".to_string(),
            ));
        }
        Ok(pool_noi / pool_debt_service)
    }
}
