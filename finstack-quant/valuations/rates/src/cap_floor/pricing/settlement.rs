//! Cash a cap or floor settles over a window, and the fixings still to come.

use super::projection::{resolve_optioned_coupon, term_index_rate};
use crate::cap_floor::CapFloor;
use finstack_quant_cashflows::builder::SchedulePeriod;
use finstack_quant_cashflows::fixings::ProjectedFixing;
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::fixings::{fixing_series_id, validate_fixing_index_id};
use finstack_quant_models::types::OptionType;

/// Payments in `(start, end]`: coupon payoffs less the holder's premium.
///
/// A coupon pays its intrinsic value on the fixings `market` knows at `start`,
/// or through [`MarketContext::get_fixings_known_through`] when that is later,
/// and on projected rates beyond.
pub(crate) fn settled_payments(
    option: &CapFloor,
    market: &MarketContext,
    start: Date,
    end: Date,
) -> Result<Vec<(Date, f64)>> {
    let paid = |date: &Date| *date > start && *date <= end;
    let premium = option.premium.filter(|(date, _)| paid(date));
    let mut payments: Vec<_> = premium
        .map(|(date, premium)| (date, -premium.amount()))
        .into_iter()
        .collect();
    let direction = OptionType::from(option.rate_option_type.is_cap());
    let strike = option.strike_f64()?;
    for period in option.pricing_periods()? {
        if paid(&period.payment_date) {
            let coupon = resolve_optioned_coupon(option, &period, market, start)?;
            payments.push((
                period.payment_date,
                option.notional.amount()
                    * coupon.accrual_year_fraction
                    * direction.intrinsic(coupon.forward, strike),
            ));
        }
    }
    Ok(payments)
}

/// Raw index observations one coupon still projects at `as_of`.
pub(crate) fn projected_fixings(
    option: &CapFloor,
    period: &SchedulePeriod,
    market: &MarketContext,
    as_of: Date,
) -> Result<Vec<ProjectedFixing>> {
    let index_id = validate_fixing_index_id(option.contractual_index())?;
    let series_id = fixing_series_id(index_id);
    if option.overnight_coupon.is_some() {
        let coupon = resolve_optioned_coupon(option, period, market, as_of)?;
        return Ok(coupon
            .observation_exposures
            .into_iter()
            .map(|observation| ProjectedFixing {
                series_id: series_id.clone(),
                date: observation.observation_start,
                value: Some(observation.projected_rate),
            })
            .collect());
    }
    let date = period.reset_date.unwrap_or(period.accrual_start);
    if finstack_quant_cashflows::builder::rate_publication_date(index_id, date)? < as_of {
        return Ok(Vec::new());
    }
    Ok(vec![ProjectedFixing {
        series_id,
        date,
        value: Some(term_index_rate(option, period, market, as_of)?),
    }])
}
