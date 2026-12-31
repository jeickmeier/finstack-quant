//! Dividend risk calculator for equity options.
//!
//! Dividend01 is the change in PV for a 1bp (0.0001) move in dividend yield;
//! see [`crate::dividend01`] for the finite-difference
//! contract. For options, dividend yield affects the forward price
//! `F = S * exp((r - q) * T)`: a higher yield reduces the forward, making
//! calls less valuable and puts more valuable. For cash schedules, a basis-point
//! shock moves the prepaid-forward-equivalent yield and proportionally scales
//! future cash dividends while preserving dates.

use crate::dividend01::dividend01_central_diff;
use crate::equity_option::EquityOption;
use finstack_quant_core::Result;

use finstack_quant_core::math::units::ONE_BASIS_POINT;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// Dividend risk calculator for equity options.
pub(crate) struct DividendRiskCalculator;

impl MetricCalculator for DividendRiskCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let option: &EquityOption = context.instrument_as()?;

        let t = option.day_count.year_fraction(
            context.as_of,
            option.expiry,
            finstack_quant_core::dates::DayCountContext::default(),
        )?;
        if t <= 0.0 {
            return Ok(0.0);
        }

        let european =
            option.exercise_style == finstack_quant_models::types::ExerciseStyle::European;
        let live = |date| date > context.as_of && (!european || date <= option.expiry);
        let future = option
            .discrete_dividends
            .iter()
            .filter(|(date, _)| live(*date))
            .collect::<Vec<_>>();
        if future.is_empty() {
            return dividend01_central_diff(option, option.div_yield_id.as_ref(), context);
        }
        let detailed = super::super::pricing::inputs::collect_detailed_inputs(
            option,
            &context.curves,
            context.as_of,
        )?;
        let raw_spot = detailed.raw_spot;
        let dividend_pv = if european {
            detailed.div_pv
        } else {
            let carry = detailed.inputs.r - detailed.inputs.q;
            let mut pv = 0.0;
            for &(date, amount) in future {
                let time = option.day_count.year_fraction(
                    context.as_of,
                    date,
                    finstack_quant_core::dates::DayCountContext::default(),
                )?;
                pv += finstack_quant_core::math::scale_mul_exp(amount, -carry * time)?;
            }
            pv
        };
        if dividend_pv <= 0.0 || dividend_pv >= raw_spot || !dividend_pv.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "discrete Dividend01 requires positive dividend PV and prepaid spot".into(),
            ));
        }
        // Express the cash schedule as its prepaid-forward-equivalent yield,
        // q = -ln((S-PV(D))/S)/T. Move q by one bp, scaling future cash amounts
        // proportionally and preserving their dates. Past dividends stay fixed.
        let q = -(-dividend_pv / raw_spot).ln_1p() / t;
        let q_down = (q - ONE_BASIS_POINT).max(0.0);
        let q_up = q + ONE_BASIS_POINT;
        let price = |yield_quote: f64| -> Result<f64> {
            let scale = raw_spot * -(-yield_quote * t).exp_m1() / dividend_pv;
            let mut bumped = option.clone();
            if european {
                bumped.div_yield_id = None;
            }
            for (date, amount) in &mut bumped.discrete_dividends {
                if live(*date) {
                    *amount *= scale;
                }
            }
            bumped
                .discrete_dividends
                .retain(|(date, amount)| !live(*date) || *amount > 0.0);
            context.reprice_instrument_raw(&bumped, &context.curves, context.as_of)
        };
        finstack_quant_valuations_core::metrics::scaled_central_diff_by_width(
            price(q_up)?,
            price(q_down)?,
            q_up - q_down,
            ONE_BASIS_POINT,
        )
    }
}
