//! Forward deliverable price and registry pricer for bond futures.
//!
//! Every deliverable is carried with the contract's explicit `repo_curve_id`.

use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations_core::pricer::PricingError;
use finstack_quant_valuations_core::pricer::expect_inst;

use crate::bond::Bond;
use finstack_quant_valuations_core::instruments::Instrument;

/// Registry pricer for bond futures.
pub struct BondFuturePricer;

/// Forward clean price of `bond` on `delivery_date`, in points per 100 face.
///
/// ```text
/// Forward_Dirty = ( Spot_Dirty(S) − PV_cash(S → delivery] ) / DF(S → delivery)
/// Forward_Clean = Forward_Dirty − Accrued(delivery)
/// ```
///
/// Spot dirty price is resolved at the bond's settlement date `S` (respecting
/// any quote override on the bond, or the curve-implied dirty value at `S`
/// otherwise). Interim cashflows received after `S` and up to `delivery_date`
/// are discounted to `S` and removed, and the remaining dirty value is carried
/// from `S` to `delivery_date` on `financing_curve_id`.
///
/// # Errors
///
/// Returns an error if the discount factor to delivery is not positive and
/// finite, or bond pricing, schedule, accrual, or curve lookup fails.
pub(super) fn forward_clean_price(
    bond: &Bond,
    market: &MarketContext,
    as_of: Date,
    delivery_date: Date,
    financing_curve_id: &finstack_quant_core::types::CurveId,
) -> Result<f64> {
    let disc = market.get_discount(financing_curve_id)?;
    let held = super::basis::HeldBond::new(bond, market, as_of, delivery_date)?;
    held.forward_clean_price(disc.as_ref(), delivery_date, bond.id.as_str())
}

impl finstack_quant_valuations_core::pricer::Pricer for BondFuturePricer {
    fn key(&self) -> finstack_quant_valuations_core::pricer::PricerKey {
        finstack_quant_valuations_core::pricer::PricerKey::new(
            finstack_quant_valuations_core::pricer::InstrumentType::BondFuture,
            finstack_quant_valuations_core::pricer::ModelKey::BondFutureCleanPriceProxy,
        )
    }

    fn price_dyn(
        &self,
        instrument: &dyn finstack_quant_valuations_core::instruments::Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<finstack_quant_valuations_core::results::ValuationResult, PricingError>
    {
        // Type-safe downcast to BondFuture
        let future = expect_inst::<super::BondFuture>(
            instrument,
            finstack_quant_valuations_core::pricer::InstrumentType::BondFuture,
        )?;

        let ctx = finstack_quant_valuations_core::pricer::PricingErrorContext::new()
            .instrument_id(future.id.as_str())
            .instrument_type(finstack_quant_valuations_core::pricer::InstrumentType::BondFuture)
            .model(finstack_quant_valuations_core::pricer::ModelKey::BondFutureCleanPriceProxy);

        // Delegate to the unshocked kernel; the registry owns scenario application.
        let npv = future
            .base_value(market, as_of)
            .map_err(|e| finstack_quant_valuations_core::pricer::PricingError::from_core(e, ctx))?;

        Ok(
            finstack_quant_valuations_core::results::ValuationResult::stamped(
                future.id.as_str(),
                as_of,
                npv,
            ),
        )
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn finstack_quant_valuations_core::instruments::Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let future = expect_inst::<super::BondFuture>(
            instrument,
            finstack_quant_valuations_core::pricer::InstrumentType::BondFuture,
        )?;
        let ctx = finstack_quant_valuations_core::pricer::PricingErrorContext::new()
            .instrument_id(future.id.as_str())
            .instrument_type(finstack_quant_valuations_core::pricer::InstrumentType::BondFuture)
            .model(finstack_quant_valuations_core::pricer::ModelKey::BondFutureCleanPriceProxy);
        future
            .base_value_raw_with_currency(market, as_of)
            .map_err(|e| finstack_quant_valuations_core::pricer::PricingError::from_core(e, ctx))
    }
}
