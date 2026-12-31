//! Position sizing and shock declaration for standard metrics.
//!
//! One table says how each standard key scales with a holding and which
//! market shock defines it. A registration takes this declaration unless it
//! names a different aggregation for its instrument. A key absent from the
//! table declares none: its value (a yield, quote or ratio) is not scaled by
//! holding size. Custom keys are declared where they are registered.

use super::MetricId;
use crate::metrics::{MetricAggregation, MetricBasis, ShockBasis};

impl MetricId {
    /// Canonical sizing and shock declaration of this key.
    ///
    /// Composite keys resolve by their base name, so
    /// `bucketed_dv01::USD-OIS::10y` shares the `bucketed_dv01` declaration.
    /// Returns `None` for a custom key and for a standard key whose value does
    /// not scale with holding size.
    pub fn basis(&self) -> Option<MetricBasis> {
        let base = self.base_str();
        let (aggregation, shock) = match base {
            "dv01" | "bucketed_dv01" | "pv01" => {
                (MetricAggregation::NativeMoney, ShockBasis::DirectRate)
            }
            "cs01" | "bucketed_cs01" => (MetricAggregation::NativeMoney, ShockBasis::ParSpread),
            // A direct intensity bump is a diagnostic for testing, so it is
            // sized per position and never totalled. The market credit
            // measure is `cs01`, which bumps quotes and recalibrates.
            "hazard01" | "bucketed_hazard01" => {
                (MetricAggregation::PositionOnly, ShockBasis::HazardRate)
            }
            "accrued"
            | "clean_price"
            | "dirty_price"
            | "embedded_option_vega"
            | "hw_sigma_vega"
            | "variance_vega"
            | "bucketed_vega"
            | "cross_gamma_credit_vol"
            | "cross_gamma_rates_credit"
            | "cross_gamma_rates_vol"
            | "dividend01"
            | "foreign_rho"
            | "fx01"
            | "inflation01"
            | "inflation_convexity"
            | "ir_convexity"
            | "pv_fixed"
            | "pv_float"
            | "pv_inflation"
            | "pv_primary"
            | "pv_reference"
            // Par quotes held, recovery bumped by 0.01, hazard recalibrated.
            | "recovery01"
            | "rho"
            | "spread_gamma" => (MetricAggregation::NativeMoney, ShockBasis::None),
            "theta" | "theta_carry" | "theta_roll_down" | "carry_total" | "coupon_income"
            | "pull_to_par" | "roll_down" | "funding_cost" => {
                (MetricAggregation::ThetaPeriodMoney, ShockBasis::None)
            }
            // A default scenario scales with the holding. Two scalars average
            // over different names, so they have no portfolio total.
            "jump_to_default" | "default_payout" | "default_exposure" => {
                (MetricAggregation::PositionOnly, ShockBasis::None)
            }
            "cross_gamma_fx_rates"
            | "cross_gamma_fx_vol"
            | "cross_gamma_spot_credit"
            | "cross_gamma_spot_vol"
            | "delta"
            | "gamma"
            | "vanna"
            | "vega"
            | "volga" => (MetricAggregation::PositionOnly, ShockBasis::None),
            _ => return None,
        };
        Some(MetricBasis::new(aggregation, shock))
    }
}
