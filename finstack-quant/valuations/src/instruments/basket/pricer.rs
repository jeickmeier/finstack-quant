//! Basket NAV: constituent valuation, FX conversion and expense drag.

use super::types::{Basket, BasketConstituent, BasketExpense, ConstituentReference};
use finstack_quant_core::{
    Result,
    dates::Date,
    market_data::{context::MarketContext, scalars::MarketScalarKind},
    money::{Money, fx::FxQuery},
};

/// Net asset value per basket unit after the elected accrued expense.
pub(crate) fn nav(basket: &Basket, market: &MarketContext, as_of: Date) -> Result<Money> {
    let mut total = Money::from((0_i64, basket.reporting_currency));
    for constituent in &basket.constituents {
        let mark = marked_constituent(basket, constituent, market, as_of)?;
        total = total.checked_add(mark.checked_mul_f64(constituent.sizing.amount())?)?;
    }
    match basket.expense {
        BasketExpense::None => Ok(total),
        BasketExpense::Accrued { amount } => total.checked_sub(amount),
    }
}

/// Resolve a constituent's mark in the basket reporting currency.
pub(crate) fn marked_constituent(
    basket: &Basket,
    constituent: &BasketConstituent,
    market: &MarketContext,
    as_of: Date,
) -> Result<Money> {
    let mark = constituent_price(basket, constituent, market, as_of)?;
    to_basket_currency(basket, mark, market, as_of)
}

/// Price of one constituent in its own currency.
fn constituent_price(
    basket: &Basket,
    constituent: &BasketConstituent,
    context: &MarketContext,
    as_of: Date,
) -> Result<Money> {
    match &constituent.reference {
        ConstituentReference::Instrument(json) => json.as_dyn_instrument().value(context, as_of),
        ConstituentReference::MarketData { price_id, .. } => {
            match context.get_price(price_id.as_ref())?.get_kind() {
                MarketScalarKind::Price(money) => Ok(money),
                MarketScalarKind::Unitless(_) => {
                    Err(finstack_quant_core::Error::Validation(format!(
                        "basket '{}' market-data constituent '{}' requires an explicit currency (MarketScalar::Price), not a unitless scalar",
                        basket.id, constituent.id
                    )))
                }
            }
        }
    }
}

/// Convert `money` into the basket's reporting currency under its FX policy.
#[inline]
fn to_basket_currency(
    basket: &Basket,
    money: Money,
    context: &MarketContext,
    as_of: Date,
) -> Result<Money> {
    let target = basket.reporting_currency;
    if money.currency() == target {
        return Ok(money);
    }

    let fx = context.fx_required()?;

    let rate = fx
        .rate(FxQuery::new(
            money.currency(),
            target,
            as_of,
            basket.pricing_config.fx_policy,
        ))?
        .rate;

    Money::from_model_value(money.amount() * rate, target)
}
