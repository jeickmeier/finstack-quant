//! The bond yield clock for the carry decomposition.

use crate::bond::Bond;
use crate::bond::pricing::quote_conversions::{IcmaClock, YieldCompounding, df_from_yield};
use crate::bond::pricing::time_basis::{act365l_year_fraction, bond_coupon_periods};
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_valuations_core::metrics::MetricContext;
use finstack_quant_valuations_core::metrics::sensitivities::carry_decomposition::YieldClock;

/// Street-convention accretion on the bond's coupon frequency and day count.
///
/// ACT/ACT (ICMA) and ACT/365L keep each enclosing contractual coupon's
/// denominator when the carry horizon crosses a coupon boundary, as the bond
/// yield clock does.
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
        let df = df_from_yield(ytm, tau, YieldCompounding::Street, frequency)?;
        Ok(1.0 / df)
    }
}

#[cfg(test)]
#[path = "tests/carry.rs"]
mod tests;
