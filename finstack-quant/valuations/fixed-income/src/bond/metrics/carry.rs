//! The bond yield clock and horizon constant-yield repricing for carry
//! decomposition (VALUATIONS-BONDS-19 §4–§5).

use crate::bond::Bond;
use crate::bond::pricing::quote_conversions::{
    IcmaClock, YieldCompounding, bond_flow_times, df_from_yield, moosmuller_flow_times,
    price_from_ytm_timed_with_anchor, street_flow_times,
};
use crate::bond::pricing::settlement::{QuoteDateContext, quote_dirty_at_as_of};
use crate::bond::pricing::time_basis::{act365l_year_fraction, bond_coupon_periods};
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::Compounding;
use finstack_quant_valuations_core::metrics::MetricContext;
use finstack_quant_valuations_core::metrics::sensitivities::carry_decomposition::YieldClock;

/// Bond yield clock honoring `bond.quote_compounding` (`Simple`, `Continuous`,
/// or `Periodic(m)`) and contractual day-count boundaries (ACT/ACT ICMA and
/// ACT/365L) instead of hardcoding Street compounding (VALUATIONS-BONDS-19 §4–§5).
pub(crate) struct BondYieldClock;

impl YieldClock for BondYieldClock {
    fn accretion_factor(
        &self,
        context: &MetricContext,
        ytm: f64,
        rolled_date: Date,
    ) -> Result<f64> {
        let bond: &Bond = context.instrument_as()?;
        let frequency = bond.cashflow_spec.frequency();
        let day_count = bond.cashflow_spec.day_count();
        let tau = match day_count {
            DayCount::Act365L => {
                act365l_year_fraction(&bond_coupon_periods(bond)?, context.as_of, rolled_date)?
            }
            DayCount::ActActIsma => IcmaClock::for_bond(bond)?.years(context.as_of, rolled_date)?,
            _ => day_count.year_fraction(
                context.as_of,
                rolled_date,
                DayCountContext {
                    frequency: Some(frequency),
                    ..DayCountContext::default()
                },
            )?,
        };
        let compounding = match bond.quote_compounding {
            Compounding::Periodic(_) => YieldCompounding::Rate(bond.quote_compounding),
            Compounding::Continuous => YieldCompounding::Rate(Compounding::Continuous),
            Compounding::Simple => YieldCompounding::Rate(Compounding::Simple),
        };
        let df = df_from_yield(ytm, tau, compounding, frequency)?;
        Ok(1.0 / df)
    }
}

/// Direct horizon settlement-yield repricing `VY = Y_H = F_H * Q_H(y) + Δ_H`
/// under the elected BONDS-10 dirty-price law (VALUATIONS-BONDS-19 §4–§5).
///
/// Reprices the bond at `rolled_date` holding the opening yield `ytm` constant
/// using the actual horizon settlement date, buyer-entitled cashflows, and
/// quote branch (including Street's final-period simple rule and Moosmüller's
/// contractual anchor `w`), returning `0.0` at a proved extinguished terminal
/// cut where no remaining holder rights exist.
///
/// # Arguments
///
/// * `bond` - Bond whose contractual schedule and settlement conventions govern
///   the horizon repricing.
/// * `market` - Market context supplying curves and any required fixings.
/// * `rolled_date` - Closing horizon valuation date `H`.
/// * `ytm` - Held annual opening yield as a decimal rate.
/// * `compounding` - Elected BONDS-10 yield compounding convention.
///
/// # Errors
///
/// Returns a validation or market-lookup error when schedule generation,
/// settlement carry, or yield discounting fails.
pub fn horizon_constant_yield_value(
    bond: &Bond,
    market: &MarketContext,
    rolled_date: Date,
    ytm: f64,
    compounding: YieldCompounding,
) -> Result<f64> {
    let quote_ctx = QuoteDateContext::new(bond, market, rolled_date)?;
    let entitled = quote_ctx.entitled_flows(bond, market, rolled_date)?;
    let has_future_cash = entitled.iter().any(|(d, _)| *d > quote_ctx.quote_date);
    if !has_future_cash {
        return Ok(0.0);
    }
    let frequency = bond.cashflow_spec.frequency();
    let (timed, eff_compounding, moosmuller_w) = match compounding {
        YieldCompounding::Street => {
            let (t, c) = street_flow_times(bond, &entitled, quote_ctx.quote_date)?;
            (t, c, None)
        }
        YieldCompounding::Moosmuller => {
            let (t, w) = moosmuller_flow_times(bond, &entitled, quote_ctx.quote_date)?;
            (t, YieldCompounding::Moosmuller, Some(w))
        }
        other @ YieldCompounding::Rate(_) => (
            bond_flow_times(bond, &entitled, quote_ctx.quote_date)?,
            other,
            None,
        ),
    };
    let q_h =
        price_from_ytm_timed_with_anchor(&timed, frequency, ytm, eff_compounding, moosmuller_w)?;
    quote_dirty_at_as_of(bond, market, rolled_date, quote_ctx.quote_date, q_h)
}

#[cfg(test)]
#[path = "tests/carry.rs"]
mod tests;
