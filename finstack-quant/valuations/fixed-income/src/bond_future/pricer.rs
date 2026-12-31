//! Forward deliverable price and registry pricer for bond futures.
//!
//! Every deliverable is carried with `repo_curve_id` or, when absent, the
//! future's `discount_curve_id`.

use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_valuations_core::pricer::PricingError;
use finstack_quant_valuations_core::pricer::expect_inst;

use crate::bond::Bond;
use finstack_quant_valuations_core::instruments::Instrument;

/// Registry pricer for bond futures.
pub struct BondFuturePricer;

/// Forward clean price of `bond` on `delivery_date`, in points per 100 face.
///
/// ```text
/// Forward_Dirty = ( Spot_Dirty − PV_cash(as_of → delivery] ) / DF(as_of → delivery)
/// Forward_Clean = Forward_Dirty − Accrued(delivery)
/// ```
///
/// Interim cashflows are valued and the remaining dirty value is carried to
/// delivery on `financing_curve_id`; the long forward does not receive them.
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
    use crate::bond::pricing::settlement::settlement_accrual;
    use finstack_quant_core::math::summation::NeumaierAccumulator;

    let spot_dirty = bond.value(market, as_of)?.amount();
    let disc = market.get_discount(financing_curve_id)?;

    // One schedule feeds both the interim flows and the accrued at delivery.
    let schedule = bond.full_cashflow_schedule(market, as_of)?;
    let flows = bond.pricing_dated_cashflows_from_schedule(&schedule, as_of, as_of)?;
    let mut pv_interim = NeumaierAccumulator::new();
    for (date, amount) in &flows {
        if *date > as_of && *date <= delivery_date {
            let df = disc.df_between_dates(as_of, *date)?;
            pv_interim.add(amount.amount() * df)?;
        }
    }

    let df_to_delivery = disc.df_between_dates(as_of, delivery_date)?;
    if !df_to_delivery.is_finite() || df_to_delivery <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "discount factor from as_of to delivery ({delivery_date}) must be positive \
             and finite to compute the forward price of bond '{}', got {df_to_delivery}",
            bond.id
        )));
    }
    let forward_dirty = (spot_dirty - pv_interim.get_total()?) / df_to_delivery;
    let accrued_at_delivery = settlement_accrual(
        &schedule,
        delivery_date,
        bond.notional.currency(),
        &bond.first_ex_dates(&schedule)?,
    )?
    .amount();
    Ok((forward_dirty - accrued_at_delivery) / bond.notional.amount() * 100.0)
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
}
