//! Test-only waterfall drivers.

use super::{WaterfallPeriodResult, WaterfallRuntimeMeta, execute_waterfall};
use crate::capital_structure::{CapitalStructureState, CashflowBreakdown, WaterfallSpec};
use crate::error::Result;
use crate::evaluator::EvaluationContext;
use indexmap::IndexMap;

use crate::capital_structure::PrincipalClaim;
use finstack_quant_core::dates::{Period, PeriodId};
use finstack_quant_core::{currency::Currency, money::Money};
use time::macros::date;

/// Validate the actual spec and pass the original state and flows to the allocator.
pub(crate) fn run_waterfall(
    context: &EvaluationContext,
    spec: &WaterfallSpec,
    state: &mut CapitalStructureState,
    flows: &IndexMap<String, CashflowBreakdown>,
) -> Result<WaterfallPeriodResult> {
    spec.validate()?;
    execute_waterfall(
        context,
        spec,
        state,
        flows,
        &WaterfallRuntimeMeta::default(),
    )
}

pub(crate) fn q1_2025() -> Period {
    Period::new(
        PeriodId::quarter(2025, 1).expect("quarter"),
        finstack_quant_core::dates::PeriodCalendar::Gregorian,
        false,
    )
    .expect("canonical period")
}

pub(crate) fn march_claim(amount: i64) -> PrincipalClaim {
    PrincipalClaim::at_par(
        date!(2025 - 03 - 31),
        date!(2025 - 03 - 31),
        Money::from((amount, Currency::USD)),
    )
}
