//! Recovery01 calculator for CDS.
//!
//! PV change per +1% (0.01 absolute) recovery-rate move, by the finite
//! differences and hazard recalibration of
//! [`finstack_quant_valuations_core::metrics::sensitivities::recovery01`]. A
//! recovery change affects both the protection leg (LGD = 1 - recovery) and the
//! premium leg (accrued on default settlement); this metric captures the full
//! direct sensitivity across both legs.

use super::{deal_quote_override, market_doc_clause};
use crate::cds::CreditDefaultSwap;
use finstack_quant_core::Result;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::sensitivities::recovery01::{
    RECOVERY_BUMP, RecoveryReplayTerms, market_with_recovery,
};
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// Select one full recovery move for every live source before any replay.
/// The input is a signed change in recovery, the output is currency per point.
pub(crate) fn recovery_scenarios(
    recoveries: impl IntoIterator<Item = f64>,
    base_pv: f64,
    mut reprice: impl FnMut(f64) -> Result<f64>,
) -> Result<f64> {
    let Some((up, down, width)) = recovery_stencil(recoveries)? else {
        return Ok(0.0);
    };
    let mut value = |shift| {
        if shift == 0.0 {
            Ok(base_pv)
        } else {
            reprice(shift)
        }
    };
    let sensitivity = (value(up)? - value(down)?) / width;
    if !sensitivity.is_finite() {
        return Err(finstack_quant_core::Error::Validation(
            "Non-finite CDS recovery sensitivity".into(),
        ));
    }
    Ok(sensitivity)
}

/// High and low signed absolute recovery shifts, and their separation
/// in recovery points. Zero represents the unshocked market.
pub(crate) fn recovery_stencil(
    recoveries: impl IntoIterator<Item = f64>,
) -> Result<Option<(f64, f64, f64)>> {
    let mut up = true;
    let mut down = true;
    let mut live = false;
    for recovery in recoveries {
        crate::legs::validate_positive_lgd_recovery(recovery)?;
        live = true;
        up &= recovery + RECOVERY_BUMP < 1.0;
        down &= recovery - RECOVERY_BUMP >= 0.0;
    }
    if !live {
        return Ok(None);
    }
    Ok(Some(match (up, down) {
        (true, true) => (RECOVERY_BUMP, -RECOVERY_BUMP, 2.0),
        (true, false) => (RECOVERY_BUMP, 0.0, 1.0),
        (false, true) => (0.0, -RECOVERY_BUMP, 1.0),
        (false, false) => {
            return Err(finstack_quant_core::Error::Validation(
                "No common one-point recovery shock is admissible for every live source".into(),
            ));
        }
    }))
}

/// Recovery01 calculator for CDS.
pub(crate) struct Recovery01Calculator;

impl MetricCalculator for Recovery01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let cds: &CreditDefaultSwap = context.instrument_as()?;
        let as_of = context.as_of;
        let terms = RecoveryReplayTerms {
            discount_curve_id: cds.premium_leg.discount_curve_id.clone(),
            doc_clause: Some(market_doc_clause(cds)),
            cds_valuation_convention: Some(cds.valuation_convention),
            deal_quote_override: deal_quote_override(cds),
        };
        recovery_scenarios(
            [cds.protection_leg.recovery_rate],
            context.base_value.amount(),
            |delta| {
                let recovery = cds.protection_leg.recovery_rate + delta;
                let mut bumped_cds = cds.clone();
                bumped_cds.protection_leg.recovery_rate = recovery;
                let market = market_with_recovery(
                    context,
                    &context.curves,
                    cds.protection_leg.credit_curve_id.as_str(),
                    recovery,
                    &terms,
                    "CDS Recovery01",
                )?;
                bumped_cds.value_raw(&market, as_of)
            },
        )
    }
}
