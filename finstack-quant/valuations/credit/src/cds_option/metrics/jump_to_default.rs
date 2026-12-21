//! Jump-to-default on a CDS option: value on an immediate default of one
//! reference name less current value, in currency, from the holder's side.
//!
//! - **Single name.** A knockout option terminates on default and a receiver
//!   has nothing to exercise into, so both are worth zero after default. A
//!   non-knockout payer is paid the front-end protection the pricer already
//!   values on its default branch: `(1 − R) × N`, settled on the exercise
//!   settlement date (legal expiry when unset) and discounted to `as_of` on
//!   the option's discount curve. `jump_to_default` is that value less `PV`.
//! - **Index.** One name of the original pool defaults now: the surviving
//!   factor falls by `1 / N` and the confirmed unpaid loss rises by
//!   `(1 − R) / N`, with `N = num_constituents` and `R` the option's
//!   `recovery_rate`. The option survives and is repriced in that state on
//!   the same market, with the exercise cash and volatility held at the base
//!   resolution (as Recovery01 does). An index option without
//!   `num_constituents` is an error.
//!
//! A payer gains on an index default (more loss to exercise against) and a
//! receiver loses. Both before-expiry only: the pricer refuses later dates.

use crate::cds_option::CdsOption;
use crate::cds_option::pricer::synthetic_underlying_cds;
use crate::cds_option::spread_quadrature::Exercise;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::{Error, Result};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// Jump-to-default calculator for CDS options.
pub(crate) struct JumpToDefaultCalculator;

impl MetricCalculator for JumpToDefaultCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let option: &CdsOption = context.instrument_as()?;
        let base = context.base_value.amount();
        let as_of = context.as_of;
        if !option.underlying_is_index {
            if option.knockout || option.option_type != OptionType::Call {
                return Ok(-base);
            }
            let settlement = option.exercise_settlement_date.unwrap_or(option.expiry);
            let df = context
                .curves
                .get_discount(&option.discount_curve_id)?
                .df_between_dates(as_of, settlement)?;
            return Ok((1.0 - option.recovery_rate) * option.notional.amount() * df - base);
        }
        let names = option.num_constituents.ok_or_else(|| {
            Error::Validation(format!(
                "jump_to_default for CDS index option '{}' requires num_constituents, the \
                 original pool size",
                option.id.as_str()
            ))
        })?;
        let weight = 1.0 / f64::from(names);
        let mut defaulted = option.clone();
        defaulted.index_factor = option.index_factor - weight;
        defaulted.realized_loss = option.realized_loss + (1.0 - option.recovery_rate) * weight;
        if defaulted.index_factor <= 0.0 {
            return Err(Error::Validation(format!(
                "jump_to_default for CDS index option '{}': index_factor {} leaves no surviving \
                 name of 1/{names} to default",
                option.id.as_str(),
                option.index_factor
            )));
        }
        let exercise = Exercise::for_risk(
            option,
            &synthetic_underlying_cds(option, as_of)?,
            &context.curves,
            as_of,
        )?;
        let after = exercise.reprice(
            &defaulted,
            &synthetic_underlying_cds(&defaulted, as_of)?,
            &context.curves,
            as_of,
        )?;
        Ok(after - base)
    }
}
