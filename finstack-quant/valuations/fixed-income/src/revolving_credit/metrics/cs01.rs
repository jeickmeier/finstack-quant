//! Z-spread CS01 inputs for revolving credit facilities.
//!
//! Revolving credit is valued by [`RevolvingCreditPricer`], which discounts the
//! facility's cashflows on a single discount curve and survival-weights them
//! **only when a hazard curve is present** (plus a recovery leg). Consequently:
//!
//! - **With** a replayable credit curve, a par-spread bump followed by hazard
//!   rebootstrap moves the PV, so CS01 is reported via the canonical
//!   [`GenericParallelCs01`] calculator. An analyst-built curve without a
//!   calibration recipe has no CS01: the request is an error. Its direct
//!   hazard-rate bump is the separate testing diagnostic `hazard01`
//!   (`crate::hazard01`).
//! - **Without** a credit curve, survival is identically `1.0` and the recovery
//!   leg vanishes, so the canonical CS01 is zero. Credit-spread risk is then
//!   reported via the market-standard z-spread bump in
//!   [`ZSpreadParallelCs01`] / [`ZSpreadBucketedCs01`], using this module's
//!   deterministic holder-view flows.
//!
//! Only **deterministic** facilities expose a single holder-view schedule to
//! z-bump. A stochastic facility with no credit curve has no deterministic
//! schedule (its credit dynamics belong on a hazard curve), so requesting
//! CS01 is a validation error — a silent `0.0` would mask unmonitored credit
//! exposure. Supply a `credit_curve_id` to obtain hazard-based CS01.
//!
//! [`RevolvingCreditPricer`]: crate::revolving_credit::RevolvingCreditPricer
//! [`GenericParallelCs01`]: finstack_quant_valuations_core::metrics::sensitivities::cs01::GenericParallelCs01
//! [`ZSpreadParallelCs01`]: crate::cs01_z_spread::ZSpreadParallelCs01
//! [`ZSpreadBucketedCs01`]: crate::cs01_z_spread::ZSpreadBucketedCs01

use crate::cs01_z_spread::{ZSpreadCs01, ZSpreadCs01Inputs};
use crate::revolving_credit::RevolvingCredit;
use crate::revolving_credit::cashflow_engine::CashflowEngine;
use crate::revolving_credit::types::DrawRepaySpec;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;

impl ZSpreadCs01 for RevolvingCredit {
    fn z_spread_cs01_inputs(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<ZSpreadCs01Inputs> {
        // The facility's stated quote compounding, never derived from its
        // payment frequency (record CORE-CONVENTIONS-007 #9, O6).
        let compounding = self.quote_compounding;

        let flows = match &self.draw_repay_spec {
            DrawRepaySpec::Deterministic(_) => {
                // Reuse the pricer's deterministic schedule (same fixings path)
                // so PV_z(0) reproduces the no-credit-curve base PV.
                let schedule = CashflowEngine::deterministic(
                    self,
                    curves,
                    as_of,
                    &crate::loan_terms::LoanScheduleAdjustments::default(),
                )?;

                // `price_single_path` discounts every scheduled flow on/after
                // `as_of`; flows exactly on `as_of` carry t = 0 (zero spread
                // sensitivity), so excluding them in the bump cache is
                // immaterial to CS01.
                let mut flows: Vec<(Date, Money)> = schedule
                    .schedule
                    .get_flows()
                    .iter()
                    .filter(|cf| cf.get_date() >= as_of)
                    .map(|cf| (cf.get_date(), cf.get_amount()))
                    .collect();

                // Upfront fee is a separate PV term in the pricer, paid at the
                // commitment date and only when that date is in the future.
                let upfront = self.upfront_fee_amount()?;
                if upfront.amount() > 0.0 && self.issue_date > as_of {
                    flows.push((self.issue_date, upfront));
                }
                flows
            }
            // Stochastic facilities with no credit curve: there is no
            // deterministic schedule to z-bump, and reporting a silent 0.0
            // would hide unmonitored credit exposure (see module docs).
            DrawRepaySpec::Stochastic(_) => {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "RevolvingCredit {}: CS01 for a stochastic facility requires a \
                     credit_curve_id (hazard-based CS01); the z-spread fallback only \
                     applies to deterministic draw/repay schedules",
                    self.id
                )));
            }
        };

        Ok(ZSpreadCs01Inputs {
            settlement: as_of,
            discount_curve_id: self.discount_curve_id.clone(),
            compounding,
            flows,
        })
    }
}
