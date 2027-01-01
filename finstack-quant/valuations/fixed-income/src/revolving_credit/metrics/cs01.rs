//! Explicit credit-spread risk dispatch (Record 12 §§7–8).
//!
//! Revolving credit separates two distinct credit-spread experiments rather
//! than silently falling back from hazard-curve CS01 to a z-spread bump:
//!
//! - **Live par-CDS CS01** (`ParSpread`, the live credit risk on facilities
//!   carrying an active replayable `credit_curve_id`, or explicitly elected via
//!   `attributes.meta["cs01_experiment"] = "par_spread"`): delegates to
//!   [`GenericParallelCs01`] / [`GenericBucketedCs01`]. An unreplayable knot
//!   curve or a Constant/CIR spread process without a compatible curve fails
//!   closed.
//! - **Fixed-strip settlement Z-spread CS01** (`ZSpread`, explicitly elected
//!   via `attributes.meta["cs01_experiment"] = "z_spread"` on a deterministic
//!   facility with no active credit curve): delegates to
//!   [`ZSpreadParallelCs01::z_spread_only`] / [`ZSpreadBucketedCs01::z_spread_only`]
//!   anchored at `facility.settlement_date(as_of)` with the facility's explicit
//!   `quote_compounding` and canonical ledger flows (including any single-source
//!   upfront fee emitted by [`CashflowEngine`]).

use crate::cs01_z_spread::{
    ZSpreadBucketedCs01, ZSpreadCs01, ZSpreadCs01Inputs, ZSpreadParallelCs01,
};
use crate::revolving_credit::RevolvingCredit;
use crate::revolving_credit::cashflow_engine::CashflowEngine;
use crate::revolving_credit::types::{DrawRepaySpec, RevolvingCreditCs01Experiment};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::metrics::sensitivities::cs01::{
    GenericBucketedCs01, GenericParallelCs01,
};
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// Resolve the admitted CS01 experiment for `facility`, rejecting implicit
/// fallback to z-spread when no credit curve or explicit election is present.
fn resolve_cs01_experiment(
    facility: &RevolvingCredit,
) -> finstack_quant_core::Result<RevolvingCreditCs01Experiment> {
    match facility.cs01_experiment()? {
        Some(RevolvingCreditCs01Experiment::ParSpread) => {
            if facility.credit_curve_id.is_none() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "RevolvingCredit '{}': cs01_experiment=\"par_spread\" requires an active \
                     replayable credit_curve_id",
                    facility.id
                )));
            }
            Ok(RevolvingCreditCs01Experiment::ParSpread)
        }
        Some(RevolvingCreditCs01Experiment::ZSpread) => {
            if facility.credit_curve_id.is_some() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "RevolvingCredit '{}': fixed-strip cs01_experiment=\"z_spread\" requires no \
                     active credit_curve_id",
                    facility.id
                )));
            }
            if !facility.is_deterministic() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "RevolvingCredit '{}': fixed-strip cs01_experiment=\"z_spread\" requires a \
                     deterministic schedule",
                    facility.id
                )));
            }
            Ok(RevolvingCreditCs01Experiment::ZSpread)
        }
        None => {
            if facility.credit_curve_id.is_some() {
                Ok(RevolvingCreditCs01Experiment::ParSpread)
            } else {
                Err(finstack_quant_core::Error::Validation(format!(
                    "RevolvingCredit '{}': CS01 has no active replayable credit_curve_id and no \
                     explicit experiment election; attach a replayable credit_curve_id for par-CDS \
                     CS01 or set attributes.meta[\"cs01_experiment\"] = \"z_spread\" on a \
                     deterministic facility for fixed-strip settlement Z-spread risk",
                    facility.id
                )))
            }
        }
    }
}

/// Parallel CS01 calculator enforcing explicit experiment election (Record 12 §§7–8).
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct RevolvingCreditCs01Calculator;

impl MetricCalculator for RevolvingCreditCs01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let experiment = {
            let facility: &RevolvingCredit = context.instrument_as()?;
            resolve_cs01_experiment(facility)?
        };
        match experiment {
            RevolvingCreditCs01Experiment::ParSpread => GenericParallelCs01.calculate(context),
            RevolvingCreditCs01Experiment::ZSpread => {
                ZSpreadParallelCs01::<RevolvingCredit>::z_spread_only().calculate(context)
            }
        }
    }
}

/// Bucketed CS01 calculator enforcing explicit experiment election (Record 12 §§7–8).
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct RevolvingCreditBucketedCs01Calculator;

impl MetricCalculator for RevolvingCreditBucketedCs01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let experiment = {
            let facility: &RevolvingCredit = context.instrument_as()?;
            resolve_cs01_experiment(facility)?
        };
        match experiment {
            RevolvingCreditCs01Experiment::ParSpread => GenericBucketedCs01.calculate(context),
            RevolvingCreditCs01Experiment::ZSpread => {
                ZSpreadBucketedCs01::<RevolvingCredit>::z_spread_only().calculate(context)
            }
        }
    }
}

impl ZSpreadCs01 for RevolvingCredit {
    fn z_spread_cs01_quoted_spread(&self) -> Option<f64> {
        self.instrument_pricing_overrides
            .market_quotes
            .quoted_discount_margin
    }

    fn z_spread_cs01_conflict_label(&self) -> &str {
        self.id.as_str()
    }

    fn z_spread_cs01_quoted_dirty(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Option<f64>> {
        let Some(px) = self
            .instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct
        else {
            return Ok(None);
        };
        let settlement = self.settlement_date(as_of)?;
        let schedule = CashflowEngine::deterministic(
            self,
            curves,
            as_of,
            &crate::loan_terms::LoanScheduleAdjustments::default(),
        )?;
        let drawn = super::drawn_at(self, as_of, settlement)?.amount();
        let accrued = super::quotes::accrued_interest(self, &schedule.schedule, settlement)?;
        Ok(Some(px / 100.0 * drawn + accrued))
    }

    fn z_spread_cs01_inputs(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<ZSpreadCs01Inputs> {
        let compounding = self.quote_compounding;
        let settlement = self.settlement_date(as_of)?;

        let flows = match &self.draw_repay_spec {
            DrawRepaySpec::Deterministic(_) => {
                // Canonical deterministic schedule already includes any upfront
                // fee once (Record 10 §7) — no duplicate injection here.
                let schedule = CashflowEngine::deterministic(
                    self,
                    curves,
                    as_of,
                    &crate::loan_terms::LoanScheduleAdjustments::default(),
                )?;

                schedule
                    .schedule
                    .get_flows()
                    .iter()
                    .filter(|cf| cf.get_date() >= settlement && cf.get_kind().is_cash_settlement())
                    .map(|cf| (cf.get_date(), cf.get_amount()))
                    .collect::<Vec<(Date, Money)>>()
            }
            DrawRepaySpec::Stochastic(_) => {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "RevolvingCredit {}: fixed-strip z-spread CS01 applies only to deterministic \
                     draw/repay schedules",
                    self.id
                )));
            }
        };

        Ok(ZSpreadCs01Inputs {
            settlement,
            discount_curve_id: self.discount_curve_id.clone(),
            compounding,
            flows,
        })
    }
}
