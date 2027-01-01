//! Discounting kernel for non-callable bonds.
//!
//! Uses `Bond::pricing_dated_cashflows` (internal helper) for discount flows:
//! coupons, amortization, and positive notional (redemption). Negative
//! notionals and PIK are excluded as they are not discounted receipt flows.
//!
//! # Pricing Formula
//!
//! The present value is computed by discounting all future holder-view cashflows:
//! ```text
//! PV = Σ CF_i · DF(as_of → t_i)
//! ```
//! where:
//! - `CF_i` are holder-view cashflows (coupons, amortization, redemption)
//! - `DF(as_of → t_i)` is the discount factor from valuation date to cashflow date
//!
//! # Settlement Convention
//!
//! Settlement days (`bond.settlement_days`) affect how market **quotes** are
//! interpreted (e.g., accrued interest at settlement date), but the instrument
//! PV is always anchored at `as_of`. The quote engine handles settlement-date
//! accrued interest separately when computing quote-derived metrics (YTM, Z-spread, etc.).
//!
//! # Examples
//!
//! Bond pricing is performed via the [`Instrument`] trait or the pricer registry:
//!
//! ```
//! use finstack_quant_valuations_fixed_income::bond::Bond;
//! use finstack_quant_valuations_core::instruments::Instrument;
//! use finstack_quant_core::market_data::context::MarketContext;
//! use finstack_quant_core::market_data::term_structures::DiscountCurve;
//! use finstack_quant_core::dates::DayCount;
//! use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
//! use time::macros::date;
//!
//! # fn main() -> finstack_quant_core::Result<()> {
//! let bond = Bond::example()?;
//! let as_of = date!(2024-01-15);
//! let market = MarketContext::new().insert(
//!     DiscountCurve::builder("USD-TREASURY")
//!         .base_date(as_of)
//!         .day_count(DayCount::Act365F)
//!         .knots([(0.0, 1.0), (30.0, 0.40)])
//!         .interp(InterpStyle::Linear)
//!         .extrapolation(ExtrapolationPolicy::Extend)
//!         .build()?,
//! ).expect("insert market curve");
//!
//! // Use Instrument trait for public API
//! let pv = bond.value(&market, as_of)?;
//! assert!(pv.amount() > 0.0);
//! # Ok(())
//! # }
//! ```
//!
//! [`Instrument`]: finstack_quant_valuations_core::instruments::Instrument

use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;

use crate::bond::Bond;

/// Price the settlement buyer claim `J(s)` of a non-callable bond at `as_of`
/// with a constant OAS applied to discounting (VALUATIONS-BONDS-02 §4 & -12 §7).
///
/// Includes only cashflows strictly after `quote_date` and cum-coupon at
/// `quote_date`, discounted from `as_of` on the valuation-date snapshot.
pub(crate) fn price_buyer_claim_with_oas(
    bond: &Bond,
    context: &MarketContext,
    as_of: Date,
    quote_date: Date,
    oas_quote_decimal: f64,
) -> Result<f64> {
    if quote_date <= as_of {
        return price_with_oas(bond, context, as_of, oas_quote_decimal);
    }
    if !oas_quote_decimal.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "discounting OAS must be finite, got {oas_quote_decimal}"
        )));
    }
    let flows = bond.pricing_dated_cashflows_at(context, as_of, quote_date)?;
    let discount = context.get_discount(bond.discount_curve_id.as_str())?;
    let mut pv = finstack_quant_core::math::summation::NeumaierAccumulator::default();
    if oas_quote_decimal == 0.0 {
        for (date, amount) in flows {
            if date > quote_date {
                pv.add(amount.amount() * discount.df_between_dates(as_of, date)?)?;
            }
        }
        return pv.get_total();
    }
    for (date, amount) in flows {
        if date > quote_date {
            pv.add(
                amount.amount()
                    * cash_factor(bond, discount.as_ref(), as_of, date, oas_quote_decimal)?,
            )?;
        }
    }
    pv.get_total()
}

/// Price a non-callable bond with a constant OAS applied to discounting.
///
/// The input uses the bond's configured OAS quote compounding and is
/// converted to a continuously compounded spread before it is applied to
/// each contractual cashflow. Embedded rights are validated by the
/// model-dispatch boundary before this scalar kernel is called.
pub(crate) fn price_with_oas(
    bond: &Bond,
    context: &MarketContext,
    as_of: Date,
    oas_quote_decimal: f64,
) -> Result<f64> {
    if !oas_quote_decimal.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "discounting OAS must be finite, got {oas_quote_decimal}"
        )));
    }
    let flows = bond.pricing_dated_cashflows(context, as_of)?;
    let discount = context.get_discount(bond.discount_curve_id.as_str())?;
    let mut pv = finstack_quant_core::math::summation::NeumaierAccumulator::default();
    if oas_quote_decimal == 0.0 {
        for (date, amount) in flows {
            pv.add(amount.amount() * discount.df_between_dates(as_of, date)?)?;
        }
        return pv.get_total();
    }
    for (date, amount) in flows {
        pv.add(
            amount.amount() * cash_factor(bond, discount.as_ref(), as_of, date, oas_quote_decimal)?,
        )?;
    }
    pv.get_total()
}

/// Discount factor including the bond's OAS in its quote compounding.
pub(crate) fn cash_factor(
    bond: &Bond,
    discount: &dyn Discounting,
    as_of: Date,
    date: Date,
    oas_quote_decimal: f64,
) -> Result<f64> {
    let time = discount.time_between_dates(as_of, date)?;
    let curve_df = discount.df_between_dates(as_of, date)?;
    bond.oas_compounding()?
        .spread_discount_factor(curve_df, time, oas_quote_decimal)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bond::{CallPut, CallPutSchedule};
    use time::macros::date;

    #[test]
    fn discounting_model_rejects_embedded_rights() {
        let mut bond = Bond::example().expect("example bond");
        bond.call_put = Some(CallPutSchedule {
            calls: vec![CallPut {
                start: date!(2027 - 01 - 01),
                end: date!(2027 - 01 - 01),
                price_pct_of_par: 100.0,
                make_whole: None,
            }],
            puts: Vec::new(),
        });

        let error = bond
            .price_at_oas_for_model_outcome(
                finstack_quant_valuations_core::pricer::ModelKey::Discounting,
                &MarketContext::new(),
                date!(2025 - 01 - 01),
                0.0,
            )
            .expect_err("discounting must not silently ignore embedded rights");
        assert!(error.to_string().contains("non-callable"), "{error}");
    }
}
