//! Fixed-coupon CDS quote conversion and repricing on the fitted curve.

use crate::quotes::CdsQuote;
use finstack_quant_core::dates::{Date, calendar_by_id_strict};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_core::math::units::BASIS_POINTS_PER_UNIT;
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_credit::cds::{CreditDefaultSwap, IsdaCdsSchedule};

/// Cash amounts are clean fractions of current notional at CDS settlement.
pub(super) struct IsdaQuote {
    schedule: IsdaCdsSchedule,
    coupon: f64,
    upfront: f64,
    settlement_df: f64,
}

impl IsdaQuote {
    pub(super) fn new(
        quote: &CdsQuote,
        cds: &CreditDefaultSwap,
        market: &MarketContext,
        as_of: Date,
        recovery_rate: f64,
    ) -> Result<Self> {
        let settlement = match cds.upfront {
            Some((date, _)) => date,
            None => {
                let calendar = cds.premium_leg.calendar_id.as_deref().ok_or_else(|| {
                    Error::Validation("CDS quote requires a cash calendar".into())
                })?;
                IsdaCdsSchedule::spot_settlement(as_of, calendar_by_id_strict(calendar)?)?
            }
        };
        let disc = market.get_discounting(&cds.premium_leg.discount_curve_id)?;
        // Preflight permits quote recovery to differ by a rounding tolerance.
        // Both conversion and repricing must use the curve's recovery exactly.
        let mut trade = cds.clone();
        trade.protection_leg.recovery_rate = recovery_rate;
        let schedule = IsdaCdsSchedule::new(&trade, disc.as_ref(), as_of, settlement)?;
        let coupon = quote.coupon_bp() / BASIS_POINTS_PER_UNIT;
        let upfront = match quote {
            CdsQuote::CdsParSpread { .. } => 0.0,
            CdsQuote::CdsQuotedSpread { spread_bp, .. } => {
                // Fit a flat hazard to this conventional spread in isolation.
                // The term curve targets the resulting fixed-coupon upfront.
                let (protection, annuity) =
                    schedule.at_spread(*spread_bp / BASIS_POINTS_PER_UNIT)?;
                protection - coupon * annuity
            }
            CdsQuote::CdsUpfront { .. } => {
                // The common quote builder has already converted actual
                // cash into clean principal at the same settlement date.
                let (_, principal) = cds.upfront.ok_or_else(|| {
                    Error::Validation("CDS upfront quote requires booked principal".into())
                })?;
                principal.amount() / cds.notional.amount()
            }
        };
        Ok(Self {
            schedule,
            coupon,
            upfront,
            settlement_df: disc.df_between_dates(as_of, settlement)?,
        })
    }

    pub(super) fn residual(&self, curve: &HazardCurve) -> Result<f64> {
        let (protection, annuity) = self.schedule.legs(curve)?;
        Ok((protection - self.coupon * annuity - self.upfront) * self.settlement_df)
    }

    pub(super) fn par_spread_bp(&self, curve: &HazardCurve) -> Result<f64> {
        let (protection, annuity) = self.schedule.legs(curve)?;
        Ok(BASIS_POINTS_PER_UNIT * protection / annuity)
    }
}
