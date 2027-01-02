//! Basket NAV: constituent valuation, FX conversion and expense drag.

use super::types::{Basket, BasketConstituent, BasketExpense, ConstituentReference};
use finstack_quant_core::{
    Result,
    currency::Currency,
    dates::Date,
    market_data::{context::MarketContext, scalars::MarketScalarKind},
    math::summation::NeumaierAccumulator,
    money::{Money, fx::FxQuery},
};

/// Unrounded raw net asset value per basket unit after the elected accrued expense.
pub(crate) fn nav_raw(basket: &Basket, market: &MarketContext, as_of: Date) -> Result<f64> {
    let mut total = NeumaierAccumulator::new();
    for constituent in &basket.constituents {
        let (amount, currency) = constituent_price_raw(basket, constituent, market, as_of)?;
        let converted = convert_to_basket_currency_raw(basket, amount, currency, market, as_of)?;
        total.add(converted * constituent.sizing.amount())?;
    }
    let gross = total.get_total()?;
    match basket.expense {
        BasketExpense::None => Ok(gross),
        BasketExpense::Accrued { amount } => {
            if amount.currency() != basket.reporting_currency {
                return Err(finstack_quant_core::Error::CurrencyMismatch {
                    expected: basket.reporting_currency,
                    actual: amount.currency(),
                });
            }
            Ok(gross - amount.amount())
        }
    }
}

/// Resolve a constituent's mark in the basket reporting currency.
pub(crate) fn marked_constituent(
    basket: &Basket,
    constituent: &BasketConstituent,
    market: &MarketContext,
    as_of: Date,
) -> Result<Money> {
    let (amount, currency) = constituent_price_raw(basket, constituent, market, as_of)?;
    let converted = convert_to_basket_currency_raw(basket, amount, currency, market, as_of)?;
    Money::from_model_value(converted, basket.reporting_currency)
}

/// Unrounded raw price of one constituent in its own currency.
fn constituent_price_raw(
    basket: &Basket,
    constituent: &BasketConstituent,
    context: &MarketContext,
    as_of: Date,
) -> Result<(f64, Currency)> {
    match &constituent.reference {
        ConstituentReference::Instrument(json) => json
            .as_dyn_instrument()
            .value_raw_with_currency(context, as_of),
        ConstituentReference::MarketData { price_id, .. } => {
            match context.get_price(price_id.as_ref())?.get_kind() {
                MarketScalarKind::Price(money) => Ok((money.amount(), money.currency())),
                MarketScalarKind::EquityQuote { value, currency } => Ok((value, currency)),
                MarketScalarKind::Unitless(_) => {
                    Err(finstack_quant_core::Error::Validation(format!(
                        "basket '{}' market-data constituent '{}' requires an explicit currency (MarketScalar::Price or EquityQuote), not a unitless scalar",
                        basket.id, constituent.id
                    )))
                }
            }
        }
    }
}

/// Convert raw `amount` in `currency` into the basket's reporting currency under its FX policy.
#[inline]
fn convert_to_basket_currency_raw(
    basket: &Basket,
    amount: f64,
    currency: Currency,
    context: &MarketContext,
    as_of: Date,
) -> Result<f64> {
    let target = basket.reporting_currency;
    if currency == target {
        return Ok(amount);
    }

    let fx = context.fx_required()?;

    let rate = fx
        .rate(FxQuery::new(
            currency,
            target,
            as_of,
            basket.pricing_config.fx_policy,
        ))?
        .rate;

    Ok(amount * rate)
}
