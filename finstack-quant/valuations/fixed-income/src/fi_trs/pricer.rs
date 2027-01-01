//! Fixed Income Index TRS pricing - carry/yield analytics model.
//!
//! This module implements **carry-oriented analytics** for the total return leg of fixed income index TRS
//! using a carry-based model where the index yield drives the expected total return.
//!
//! # Model Choice
//!
//! For fixed income index TRS, two approaches exist:
//!
//! 1. **No-arbitrage forward model**: `F_t = S_0 * e^{(r-y)*t}`, total return equals
//!    the risk-free rate. Mathematically correct but has no yield sensitivity since
//!    the price return and income terms cancel exactly under the multiplicative formula.
//!
//! 2. **Carry model** (used here): Total return per period = `e^{y * dt} - 1`.
//!    This models the index as earning its yield continuously, which is the primary
//!    economic driver of FI index TRS. Rate sensitivity comes from discounting future
//!    payments and is captured separately by the DV01/DurationDv01 metrics.
//!
//! We use the carry model because:
//! - FI index TRS are fundamentally carry products (yield vs financing cost)
//! - Yield sensitivity is essential for what-if analysis and hedge ratio computation
//! - It matches how dealers think about TRS economics: par spread ≈ yield - financing rate
//!
//! This is **not** a full production mark-to-market model for fixed income index TRS.
//! It intentionally omits roll-down and mark-to-market from underlying rate/spread moves.

use super::types::FiIndexTotalReturnSwap;
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::{
    PeriodReturnInputs, TotalReturnLegParams, TrsEngine, TrsReturnModel,
};

/// Extracts index yield from market data.
///
/// # Yield Convention
///
/// The scalar must represent a **continuously compounded** annualized yield.
/// If your source provides a bond-equivalent yield (semiannual compounding),
/// convert before populating the market context:
///
/// ```text
/// y_continuous = 2 * ln(1 + y_bey / 2)
/// ```
///
/// Using a semiannual BEY directly will introduce a systematic carry
/// overestimate of ~1-3 bp/quarter for typical IG yields.
///
/// # Errors
///
/// Returns `NotFound` if `yield_id` is configured but the corresponding market
/// data is missing (this prevents silent zero-yield assumptions that would
/// materially affect carry calculations), and `Validation` if the scalar is a
/// price rather than a unitless yield.
fn extract_index_yield(trs: &FiIndexTotalReturnSwap, context: &MarketContext) -> Result<f64> {
    match &trs.underlying.yield_id {
        Some(id) => finstack_quant_valuations_core::instruments::pricing::market_inputs::get_unitless_scalar_strict(
            context,
            id.as_str(),
            "FI index TRS yield",
        ),
        None => Err(finstack_quant_core::Error::Validation(format!(
            "FiIndexTotalReturnSwap '{}': explicit yield_id is required to project carry \
             for unresolved return periods (use a zero scalar for intentional zero carry)",
            trs.id.as_str()
        ))),
    }
}

/// Reads the live index level used to value the period in progress.
///
/// The scalar keyed by `underlying.index_id` is a price level in the index's
/// own units (unitless, or a price in the base currency).
///
/// # Errors
///
/// Returns an error if the level is missing, has the wrong currency, or is
/// not positive and finite.
pub(super) fn extract_index_level(
    trs: &FiIndexTotalReturnSwap,
    context: &MarketContext,
) -> Result<f64> {
    let id = trs.underlying.index_id.as_str();
    let scalar = context.get_price(id).map_err(|_| {
        finstack_quant_core::Error::Validation(format!(
            "FiIndexTotalReturnSwap '{}': index level '{}' is required to value the \
             period in progress but is not in the market context",
            trs.id.as_str(),
            id
        ))
    })?;
    let level =
        finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
            scalar,
            trs.underlying.currency,
        )?;
    if !level.is_finite() || level <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "FiIndexTotalReturnSwap '{}': index level '{}' must be positive and finite, got {}",
            trs.id.as_str(),
            id,
            level
        )));
    }
    Ok(level)
}

/// Fixed income index return model using the carry/yield approach.
///
/// Models the total return per period as:
///
/// ```text
/// Total Return = e^{y * dt} - 1
/// ```
///
/// where `y` is the continuous index yield and `dt` is the accrual period year fraction.
///
/// For the period in progress on the valuation date the return is
/// `S · e^{y·τ} / L − 1`, where `S` is the live index level
/// (`underlying.index_id`), `L` is the reset level (`initial_level`) and `τ`
/// is the schedule year fraction from `as_of` to the period end.
///
/// This is the exponential (multiplicative) form of the income-based return model.
/// For typical quarterly periods and HY yields (5-6%), the difference between
/// `e^{y*dt} - 1` and the linear approximation `y*dt` is about 1bp/quarter.
///
/// # Rate sensitivity
///
/// Rate sensitivity in the total return leg comes from discounting future payments
/// (handled by `TrsEngine`). Direct rate sensitivity of the underlying index is
/// captured by the `DurationDv01` metric.
struct FiIndexReturnModel<'a> {
    trs: &'a FiIndexTotalReturnSwap,
}

impl TrsReturnModel for FiIndexReturnModel<'_> {
    fn period_return(&self, inputs: &PeriodReturnInputs, context: &MarketContext) -> Result<f64> {
        let PeriodReturnInputs {
            period_start,
            period_end,
            t_start,
            ..
        } = *inputs;
        let series = match self.trs.fixing_series_id.as_deref() {
            Some(id) => match context.get_series(id) {
                Ok(series) => Some(series),
                Err(finstack_quant_core::Error::Input(
                    finstack_quant_core::InputError::NotFound { .. },
                )) => None,
                Err(err) => return Err(err),
            },
            None => None,
        };
        // A held level comes first: the series can record a later observation
        // that a roll of the opening market does not know.
        let recorded = |date: Date| -> Result<Option<f64>> {
            if let Some(&(_, level)) = self.trs.theta_fixings.iter().find(|(d, _)| *d == date) {
                return Ok(Some(level));
            }
            let Some(series) = series else {
                return Ok(None);
            };
            match series.get_value_exact(date) {
                Ok(level) => Ok(Some(level)),
                Err(finstack_quant_core::Error::Input(
                    finstack_quant_core::InputError::NotFound { .. },
                )) => Ok(None),
                Err(err) => Err(err),
            }
        };
        let fixing = |date: Date| -> Result<f64> {
            let level = if let Some(level) = recorded(date)? {
                level
            } else if let Some(id) = &self.trs.fixing_series_id {
                return Err(finstack_quant_core::Error::Input(
                    finstack_quant_core::InputError::NotFound {
                        id: match series {
                            Some(_) => format!("series '{id}' observation on {date}"),
                            None => id.to_string(),
                        },
                    },
                ));
            } else if date == self.trs.schedule.reset_date_for(self.trs.schedule.start)? {
                self.trs.initial_level.ok_or_else(|| {
                    finstack_quant_core::Error::Validation(format!(
                        "FI TRS requires initial_level or a fixing series for {date}"
                    ))
                })?
            } else {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "FI TRS requires a fixing series with an exact endpoint level on {date}"
                )));
            };
            if !level.is_finite() || level <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "FI TRS endpoint level on {date} must be positive and finite"
                )));
            }
            Ok(level)
        };
        // On a market that knows later resets, a completed period settles on its
        // recorded levels. It may project while it is neither paid nor recorded.
        let known = context.get_information_date(inputs.as_of);
        let first_reset = self.trs.schedule.reset_date_for(self.trs.schedule.start)?;
        let observed_start_level = |date: Date| -> Result<Option<f64>> {
            if let Some(level) = recorded(date)? {
                return Ok(Some(level));
            }
            if date == first_reset {
                return Ok(self.trs.initial_level);
            }
            Ok(None)
        };
        let completed = period_end <= inputs.as_of
            || (period_end <= known
                && (recorded(period_end)?.is_some()
                    || self.trs.schedule.payment_date_for(period_end)? <= known));
        if completed {
            return Ok(fixing(period_end)? / fixing(period_start)? - 1.0);
        }
        // Rec 16 §2: with an authoritative start level (including on as_of == period_start
        // or a binding first observation already known before its date) and an eligible
        // unresolved end, carry the live index level I_V from as_of to period_end on ACT/365F.
        if t_start < 0.0 || observed_start_level(period_start)?.is_some() {
            let reset_level = fixing(period_start)?;
            let index_level = extract_index_level(self.trs, context)?;
            let index_yield = extract_index_yield(self.trs, context)?;
            let ctx = finstack_quant_core::dates::DayCountContext::default();
            let remaining = finstack_quant_core::dates::DayCount::Act365F.year_fraction(
                inputs.as_of,
                period_end,
                ctx,
            )?;
            return Ok(index_level * (index_yield * remaining).exp() / reset_level - 1.0);
        }
        let index_yield = extract_index_yield(self.trs, context)?;
        // Carry accrues on ACT/365F with continuous compounding per Rec 16 §2.
        let ctx = finstack_quant_core::dates::DayCountContext::default();
        let dt = finstack_quant_core::dates::DayCount::Act365F.year_fraction(
            period_start,
            period_end,
            ctx,
        )?;

        // Multiplicative income return: expm1(y * dt).
        Ok((index_yield * dt).exp_m1())
    }
}

/// Calculates the present value of the total return leg for a fixed income index TRS.
///
/// Uses a carry/yield model where the expected total return per period is `e^{y * dt} - 1`.
/// Each period's return is discounted back to the valuation date using the discount curve.
///
/// # Arguments
/// * `trs` — The fixed income index TRS instrument
/// * `context` — Market context containing curves and market data
/// * `as_of` — Valuation date
///
/// # Returns
/// Present value of the total return leg in the instrument's currency.
///
/// # Errors
///
/// Returns an error if:
/// - The TRS has already matured (`end <= as_of`)
/// - The yield_id is configured but missing from the market context
/// - A period is in progress and `initial_level` or the index level is missing
/// - The discount curve is not found
pub(crate) fn pv_total_return_leg(
    trs: &FiIndexTotalReturnSwap,
    context: &MarketContext,
    as_of: Date,
) -> Result<Money> {
    let raw = pv_total_return_leg_raw(trs, context, as_of)?;
    Money::new(raw, trs.notional.currency())
}

/// Calculates the unrounded `f64` present value of the total return leg for a
/// fixed income index TRS without intermediate `Money` rounding.
pub(crate) fn pv_total_return_leg_raw(
    trs: &FiIndexTotalReturnSwap,
    context: &MarketContext,
    as_of: Date,
) -> Result<f64> {
    use finstack_quant_core::dates::DayCountContext;
    use finstack_quant_core::market_data::traits::Discounting;
    use finstack_quant_core::math::summation::NeumaierAccumulator;

    // Warn once per process, not on every valuation call (batch pricing and
    // FD sensitivities call this hundreds of times).
    static CARRY_MODEL_WARNING: std::sync::Once = std::sync::Once::new();
    CARRY_MODEL_WARNING.call_once(|| {
        tracing::warn!(
            "FiIndexTotalReturnSwap total-return leg uses a carry-only analytic model; \
             it is not a full mark-to-market index return model"
        );
    });
    let disc = context.get_discount(trs.financing_leg.discount_curve_id.as_str())?;
    let include_today =
        finstack_quant_valuations_core::instruments::Instrument::includes_valuation_date_cashflows(
            trs,
        );
    let model = FiIndexReturnModel { trs };
    let resets = trs.schedule.reset_dates()?;
    let day_count = trs.schedule.params.get_day_count();
    let notional = trs.notional.amount();
    let mut pv = NeumaierAccumulator::new();
    for window in resets.windows(2) {
        let (period_start, period_end) = (window[0], window[1]);
        let payment_date = trs.schedule.payment_date_for(period_end)?;
        let eligible = if include_today {
            payment_date >= as_of
        } else {
            payment_date > as_of
        };
        if !eligible || period_start == period_end {
            continue;
        }
        let t_start =
            day_count.signed_year_fraction(as_of, period_start, DayCountContext::default())?;
        let t_end =
            day_count.signed_year_fraction(as_of, period_end, DayCountContext::default())?;
        let total_return = model.period_return(
            &PeriodReturnInputs {
                as_of,
                period_start,
                period_end,
                t_start,
                t_end,
            },
            context,
        )?;
        if !total_return.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "TRS return model produced non-finite return ({total_return}) for period {period_start} to {period_end}"
            )));
        }
        let df = if payment_date == as_of {
            1.0
        } else {
            disc.df_between_dates(as_of, payment_date)?
        };
        pv.add(notional * total_return * df)?;
    }
    pv.get_total()
}

/// Calculates the unrounded `f64` net present value of a fixed income index TRS.
pub(crate) fn base_value_raw(
    trs: &FiIndexTotalReturnSwap,
    context: &MarketContext,
    as_of: Date,
) -> Result<f64> {
    use finstack_quant_core::market_data::traits::Discounting;
    use finstack_quant_core::math::summation::NeumaierAccumulator;

    trs.validate()?;
    let total_return_pv = pv_total_return_leg_raw(trs, context, as_of)?;
    let include_today =
        finstack_quant_valuations_core::instruments::Instrument::includes_valuation_date_cashflows(
            trs,
        );
    let (fin_flows, _) = TrsEngine::cashflows_financing_leg_with_fixings(
        &trs.financing_leg,
        &trs.schedule,
        trs.notional,
        context,
        as_of,
        include_today,
    )?;
    let disc = context.get_discount(trs.financing_leg.discount_curve_id.as_str())?;
    let mut financing_pv = NeumaierAccumulator::new();
    for (payment_date, amount) in fin_flows {
        let df = if payment_date == as_of {
            1.0
        } else {
            disc.df_between_dates(as_of, payment_date)?
        };
        financing_pv.add(amount.amount() * df)?;
    }
    let financing_pv = financing_pv.get_total()?;
    Ok(match trs.side {
        finstack_quant_valuations_core::instruments::PayReceive::Receive => {
            total_return_pv - financing_pv
        }
        finstack_quant_valuations_core::instruments::PayReceive::Pay => {
            financing_pv - total_return_pv
        }
    })
}

/// Per-leg projected cashflows and financing fixings for a fixed-income index TRS.
pub(crate) type LegCashflows = (
    Vec<(Date, Money)>,
    Vec<(Date, Money)>,
    Vec<finstack_quant_cashflows::fixings::ProjectedFixing>,
);

/// Project per-leg cashflows using the same period calculations as present value,
/// returning `(return_leg_flows, financing_leg_flows, projected_fixings)`.
///
/// Return leg flows carry the total-return settlement signed from the holder's
/// perspective (`+` for Receive, `-` for Pay). Financing leg flows carry the
/// opposite sign (`-` for Receive, `+` for Pay).
pub(crate) fn leg_cashflows(
    trs: &FiIndexTotalReturnSwap,
    context: &MarketContext,
    as_of: Date,
) -> Result<LegCashflows> {
    trs.validate()?;
    let model = FiIndexReturnModel { trs };
    let params = TotalReturnLegParams {
        schedule: &trs.schedule,
        notional: trs.notional,
        discount_curve_id: trs.financing_leg.discount_curve_id.as_str(),
        include_today: finstack_quant_valuations_core::instruments::Instrument::includes_valuation_date_cashflows(trs),
    };
    let ret_flows =
        TrsEngine::cashflows_total_return_leg_with_model(params, context, as_of, &model)?;
    let (fin_flows, projected_fixings) = TrsEngine::cashflows_financing_leg_with_fixings(
        &trs.financing_leg,
        &trs.schedule,
        trs.notional,
        context,
        as_of,
        finstack_quant_valuations_core::instruments::Instrument::includes_valuation_date_cashflows(
            trs,
        ),
    )?;
    let sign = match trs.side {
        finstack_quant_valuations_core::instruments::PayReceive::Receive => 1.0,
        finstack_quant_valuations_core::instruments::PayReceive::Pay => -1.0,
    };
    let signed_ret = ret_flows
        .into_iter()
        .map(|(d, m)| Ok((d, Money::from_model_value(sign * m.amount(), m.currency())?)))
        .collect::<Result<Vec<_>>>()?;
    let signed_fin = fin_flows
        .into_iter()
        .map(|(d, m)| {
            Ok((
                d,
                Money::from_model_value(-sign * m.amount(), m.currency())?,
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok((signed_ret, signed_fin, projected_fixings))
}
