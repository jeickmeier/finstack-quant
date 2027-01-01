//! Equity TRS pricing - dividend yield forward model.
//!
//! This module implements the total return leg pricing for equity TRS using
//! a cost-of-carry forward model with dividend yield.

use super::types::{EquityTotalReturnSwap, TrsDividendSettlement};
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::summation::neumaier_sum;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::{
    FinancingLegFlows, PeriodReturnInputs, TotalReturnLegParams, TrsEngine, TrsReturnModel,
};

/// Extracts spot price and dividend yield from market data.
///
/// # Errors
///
/// Returns an error if:
/// - The spot price cannot be fetched from market data
/// - A dividend yield ID is provided but the lookup fails (prevents silent configuration errors)
/// - The dividend yield is a Price scalar instead of Unitless
fn extract_underlying_data(
    trs: &EquityTotalReturnSwap,
    context: &MarketContext,
) -> Result<(f64, f64)> {
    let spot =
        finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
            context.get_price(&trs.underlying.spot_id)?,
            trs.underlying.currency,
        )?;

    // When a dividend yield ID is explicitly provided, we require the lookup to succeed
    // and return a unitless scalar. Silent fallback to 0.0 would mask market data
    // configuration errors.
    let div_yield =
        finstack_quant_valuations_core::instruments::pricing::market_inputs::resolve_optional_dividend_yield(
            context,
            trs.underlying.div_yield_id.as_ref(),
        )?;

    Ok((spot, div_yield))
}

/// Equity-specific return model using cost-of-carry forward pricing.
///
/// Models the total return as:
/// - **Price return**: Forward price change using F_t = S_0 * e^{(r-q)t}.
///   For the *current* (in-progress) period the return anchors to the level
///   observed at the period start and the forward of the live spot, so the
///   realized spot move enters the PV (equity delta). Fully-future periods
///   are pure carry (the level cancels in the forward ratio).
/// - **Dividend return**: Continuous dividend yield approximation, net of withholding tax
struct EquityReturnModel<'a> {
    trs: &'a EquityTotalReturnSwap,
    /// Reset date of the schedule start, on which `initial_level` applies.
    first_reset: Date,
    /// Last date whose observations the market knows; the valuation date,
    /// except when realized period cash is collected.
    known: Date,
    spot: f64,
    div_yield: f64,
}

impl<'a> EquityReturnModel<'a> {
    fn new(trs: &'a EquityTotalReturnSwap, known: Date, spot: f64, div_yield: f64) -> Result<Self> {
        Ok(Self {
            trs,
            first_reset: trs.schedule.reset_date_for(trs.schedule.start)?,
            known,
            spot,
            div_yield,
        })
    }

    /// Observed underlying level at the start of a period, if recorded.
    ///
    /// Resolution order: `past_fixings` entry for `period_start`, then
    /// `initial_level` when the period is the first one. An entry for a date
    /// the market does not know yet is ignored.
    fn observed_period_start_level(&self, period_start: Date) -> Result<Option<f64>> {
        if let Some(level) = self.recorded_level(period_start)? {
            return Ok(Some(level));
        }
        Ok((period_start == self.first_reset)
            .then_some(self.trs.initial_level)
            .flatten())
    }

    fn recorded_level(&self, date: Date) -> Result<Option<f64>> {
        Ok(
            crate::past_fixings::fixing_on(&self.trs.past_fixings, date)?
                .filter(|_| date <= self.known),
        )
    }

    /// Whether the period return is fixed by its end level.
    ///
    /// The period has ended by the valuation date (`t_end <= 0`), or the market
    /// knows its later end. In the second case a period still unpaid may
    /// project until its reset is recorded; a paid one may not.
    fn is_completed(&self, period_end: Date, t_end: f64) -> Result<bool> {
        Ok(t_end <= 0.0
            || (period_end <= self.known
                && (self.recorded_level(period_end)?.is_some()
                    || self.trs.schedule.payment_date_for(period_end)? <= self.known)))
    }

    /// Observed underlying level at the start of the in-progress period.
    ///
    /// Errors when [`Self::observed_period_start_level`] finds none — without
    /// the observed level the realized move (and hence equity delta) cannot be
    /// computed.
    fn period_start_level(&self, period_start: Date) -> Result<f64> {
        if let Some(level) = self.observed_period_start_level(period_start)? {
            return Ok(level);
        }
        Err(finstack_quant_core::Error::Validation(format!(
            "EquityTRS '{}': the current return period started {} but no observed level is \
             available (no past_fixings entry and no applicable initial_level); provide the \
             period-start fixing to price this seasoned trade",
            self.trs.id.as_str(),
            period_start
        )))
    }

    fn period_end_level(&self, period_end: Date, as_of: Date) -> Result<f64> {
        if let Some(level) = self.recorded_level(period_end)? {
            return Ok(level);
        }
        if period_end == as_of {
            return Ok(self.spot);
        }
        Err(finstack_quant_core::Error::Validation(format!(
            "EquityTRS '{}': return period ended {} before payment but no observed \
             end-level fixing is available; provide the reset fixing to value the \
             fixed-but-unpaid cashflow",
            self.trs.id.as_str(),
            period_end
        )))
    }
}

impl TrsReturnModel for EquityReturnModel<'_> {
    fn period_return(&self, inputs: &PeriodReturnInputs, context: &MarketContext) -> Result<f64> {
        let PeriodReturnInputs {
            as_of,
            period_start,
            period_end,
            t_start,
            t_end,
        } = *inputs;
        let disc = context.get_discount(self.trs.financing_leg.discount_curve_id.as_str())?;
        let carry_disc = match &self.trs.carry_curve_id {
            Some(id) => context.get_discount(id.as_str())?,
            None => std::sync::Arc::clone(&disc),
        };

        let uses_discrete_dividends = !self.trs.discrete_dividends.is_empty();
        let carry_div_yield = self.div_yield;

        let pv_discrete_dividends_to = |target: Date| -> Result<f64> {
            if !uses_discrete_dividends {
                return Ok(0.0);
            }
            let mut values = Vec::new();
            for event in &self.trs.discrete_dividends {
                let ex_date = event.get_ex_date();
                if ex_date > as_of && ex_date <= target {
                    let df = carry_disc
                        .as_ref()
                        .df_between_dates(as_of, event.get_pay_date())?;
                    values.push(event.get_amount().amount() * df);
                }
            }
            neumaier_sum(values)
        };

        // Price return component. Completed-but-unpaid periods use both
        // contractual reset fixings; struck periods combine their start level
        // with the live spot projected to period end; other future periods
        // use deterministic carry. A period is struck once its start level is
        // known: a recorded fixing, or the authored `initial_level` for the
        // first period, including a forward-starting first period.
        let completed = self.is_completed(period_end, t_end)?;
        let has_locked_start =
            completed || t_start < 0.0 || self.observed_period_start_level(period_start)?.is_some();
        let dt = self.trs.schedule.params.get_day_count().year_fraction(
            period_start,
            period_end,
            finstack_quant_core::dates::DayCountContext::default(),
        )?;
        let tax_rate = self.trs.dividend_tax_rate;
        if !tax_rate.is_finite() || !(0.0..=1.0).contains(&tax_rate) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "EquityTRS '{}': dividend_tax_rate must be finite and in [0.0, 1.0], got {tax_rate}",
                self.trs.id.as_str()
            )));
        }

        if uses_discrete_dividends {
            let (fwd_start, fwd_end, q_carry_dt) = if completed {
                (
                    self.period_start_level(period_start)?,
                    self.period_end_level(period_end, as_of)?,
                    0.0,
                )
            } else if has_locked_start {
                let df_end = carry_disc.as_ref().df_between_dates(as_of, period_end)?;
                let start_level = self.period_start_level(period_start)?;
                let q_factor_end = (-carry_div_yield * t_end).exp();
                let ex_div_spot = self.spot * q_factor_end - pv_discrete_dividends_to(period_end)?;
                (
                    start_level,
                    ex_div_spot * df_end.recip(),
                    t_end - t_start.max(0.0),
                )
            } else {
                let df_start = carry_disc.as_ref().df_between_dates(as_of, period_start)?;
                let df_end = carry_disc.as_ref().df_between_dates(as_of, period_end)?;
                let q_factor_start = (-carry_div_yield * t_start).exp();
                let q_factor_end = (-carry_div_yield * t_end).exp();
                let fwd_start = (self.spot * q_factor_start
                    - pv_discrete_dividends_to(period_start)?)
                    * df_start.recip();
                let fwd_end = (self.spot * q_factor_end - pv_discrete_dividends_to(period_end)?)
                    * df_end.recip();
                (fwd_start, fwd_end, t_end - t_start)
            };
            if !fwd_start.is_finite() || fwd_start <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "EquityTRS '{}': period start forward/fixing must be finite and positive, got {fwd_start}",
                    self.trs.id.as_str()
                )));
            }
            let mut payment_df_cache: Option<f64> = None;
            let mut net_dividends = Vec::new();
            for event in &self.trs.discrete_dividends {
                let ex_date = event.get_ex_date();
                let pay_date = event.get_pay_date();
                let amount = event.get_amount().amount();
                let in_period = ex_date > period_start && ex_date <= period_end;
                let still_unpaid = matches!(
                    self.trs.dividend_settlement,
                    TrsDividendSettlement::AtPeriodEnd
                ) || pay_date > as_of;
                if !in_period || !still_unpaid {
                    continue;
                }
                if !amount.is_finite() || amount < 0.0 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "EquityTRS '{}': discrete dividend '{}' amount = {amount} on {ex_date} must be finite and non-negative",
                        self.trs.id.as_str(),
                        event.get_event_id()
                    )));
                }
                if amount == 0.0 {
                    continue;
                }
                let settlement_ratio = match self.trs.dividend_settlement {
                    TrsDividendSettlement::OnDividendDate => {
                        let payment_df = match payment_df_cache {
                            Some(df) => df,
                            None => {
                                let payment_date =
                                    self.trs.schedule.payment_date_for(period_end)?;
                                let df = disc.as_ref().df_between_dates(as_of, payment_date)?;
                                payment_df_cache = Some(df);
                                df
                            }
                        };
                        disc.as_ref().df_between_dates(as_of, pay_date)? / payment_df
                    }
                    TrsDividendSettlement::AtPeriodEnd => 1.0,
                };
                net_dividends.push(amount * (1.0 - tax_rate) * settlement_ratio);
            }
            let q_factor = (-carry_div_yield * q_carry_dt).exp();
            let price_ratio = fwd_end / fwd_start;
            let cont_div_return = if carry_div_yield != 0.0 && q_carry_dt > 0.0 {
                let gross_ratio = price_ratio / q_factor;
                gross_ratio * (1.0 - q_factor) * (1.0 - tax_rate)
            } else {
                0.0
            };
            Ok(neumaier_sum(
                std::iter::once(fwd_end)
                    .chain(std::iter::once(-fwd_start))
                    .chain(net_dividends),
            )? / fwd_start
                + cont_div_return)
        } else if !has_locked_start {
            // Spot cancels analytically for a fully future proportional
            // return. Evaluate the carry ratio directly to avoid numerical
            // spot sensitivity from dividing two projected spot levels.
            let df_start = carry_disc.as_ref().df_between_dates(as_of, period_start)?;
            let df_end = carry_disc.as_ref().df_between_dates(as_of, period_end)?;
            let gross_ratio = df_start / df_end;
            let carry_factor = (-carry_div_yield * (t_end - t_start)).exp();
            let price_return = gross_ratio * carry_factor - 1.0;
            let dividend_return = gross_ratio * (1.0 - carry_factor) * (1.0 - tax_rate);
            Ok(price_return + dividend_return)
        } else {
            let (fwd_start, fwd_end, unpaid_div_dt) = if completed {
                let unpaid_dt = match self.trs.dividend_settlement {
                    TrsDividendSettlement::AtPeriodEnd => dt,
                    TrsDividendSettlement::OnDividendDate => 0.0,
                };
                (
                    self.period_start_level(period_start)?,
                    self.period_end_level(period_end, as_of)?,
                    unpaid_dt,
                )
            } else {
                let df_end = carry_disc.as_ref().df_between_dates(as_of, period_end)?;
                let start_level = self.period_start_level(period_start)?;
                let fwd_spot_end = self.spot * df_end.recip() * (-carry_div_yield * t_end).exp();
                // Dividends still to pass through run from the later of
                // today and the period start (a struck forward-start period
                // earns none before it starts).
                let unpaid_dt = match self.trs.dividend_settlement {
                    TrsDividendSettlement::AtPeriodEnd => dt,
                    TrsDividendSettlement::OnDividendDate => t_end - t_start.max(0.0),
                };
                (start_level, fwd_spot_end, unpaid_dt)
            };
            if !fwd_start.is_finite() || fwd_start <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "EquityTRS '{}': period start forward/fixing must be finite and positive, got {fwd_start}",
                    self.trs.id.as_str()
                )));
            }
            let carry_factor = (-carry_div_yield * unpaid_div_dt).exp();
            let price_ratio = fwd_end / fwd_start;
            let price_return = price_ratio - 1.0;
            let gross_ratio = price_ratio / carry_factor;
            let dividend_return = gross_ratio * (1.0 - carry_factor) * (1.0 - tax_rate);
            Ok(price_return + dividend_return)
        }
    }
}

/// Calculates the present value of the total return leg for an equity TRS.
///
/// Uses a dividend yield forward model where the forward price is:
/// ```text
/// F_t = S_0 * e^{(r - q) * t}
/// ```
///
/// Total return = Price return + Dividend return
///
/// # Arguments
/// * `trs` — The equity TRS instrument
/// * `context` — Market context containing curves and market data
/// * `as_of` — Valuation date
///
/// # Returns
/// Present value of the total return leg in the instrument's currency.
///
/// # Errors
/// Returns an error if:
/// - The spot price cannot be fetched from market data
/// - The dividend yield ID is set but lookup fails (prevents silent configuration errors)
/// - The trade is seasoned (`as_of` after the first reset) with discrete
///   dividends and `initial_level` is absent (the live spot would silently
///   reset accrued performance)
/// - The initial level is non-positive or non-finite
/// - The discount curve is not found
pub(crate) fn pv_total_return_leg(
    trs: &EquityTotalReturnSwap,
    context: &MarketContext,
    as_of: Date,
) -> Result<Money> {
    let (params, model) = total_return_leg(trs, context, as_of)?;
    TrsEngine::pv_total_return_leg_with_model(params, context, as_of, &model)
}

/// Calculates the unrounded present value of the total return leg in `f64`
/// without intermediate `Money` conversion.
pub(crate) fn pv_total_return_leg_raw(
    trs: &EquityTotalReturnSwap,
    context: &MarketContext,
    as_of: Date,
) -> Result<f64> {
    use finstack_quant_core::dates::DayCountContext;
    use finstack_quant_core::math::summation::NeumaierAccumulator;

    let (params, model) = total_return_leg(trs, context, as_of)?;
    let disc = context.get_discount(params.discount_curve_id)?;
    let resets = params.schedule.reset_dates()?;
    let day_count = params.schedule.params.get_day_count();
    let mut pv = NeumaierAccumulator::new();
    for window in resets.windows(2) {
        let (period_start, period_end) = (window[0], window[1]);
        let payment_date = params.schedule.payment_date_for(period_end)?;
        let eligible = if params.include_today {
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
            disc.as_ref().df_between_dates(as_of, payment_date)?
        };
        pv.add(params.notional.amount() * total_return * df)?;
    }
    pv.get_total()
}

/// Project both legs with the same period calculations as present value,
/// netted per payment date and signed by `side` (receive the total return,
/// pay financing for `Receive`), with the financing-index fixings they project.
pub(crate) fn net_cashflows(
    trs: &EquityTotalReturnSwap,
    context: &MarketContext,
    as_of: Date,
) -> Result<FinancingLegFlows> {
    trs.validate()?;
    let (params, model) = total_return_leg(trs, context, as_of)?;
    TrsEngine::net_cashflows_with_model(
        params,
        &trs.financing_leg,
        trs.side,
        context,
        as_of,
        &model,
    )
}

/// Total-return leg inputs and return model shared by PV and cashflow
/// projection.
fn total_return_leg<'a>(
    trs: &'a EquityTotalReturnSwap,
    context: &MarketContext,
    as_of: Date,
) -> Result<(TotalReturnLegParams<'a>, EquityReturnModel<'a>)> {
    let (spot, div_yield) = extract_underlying_data(trs, context)?;
    // For an unseasoned trade (as_of on or before the first reset) today's
    // spot IS the inception level. With continuous dividend yield the level
    // cancels out of every future-period forward ratio, so a seasoned trade
    // whose period-start fixing comes from `past_fixings` prices correctly
    // without `initial_level`. With DISCRETE dividends the level enters the
    // forward additively and no longer cancels: substituting spot would
    // silently reset accrued performance to zero, so require it.
    let model = EquityReturnModel::new(trs, context.get_information_date(as_of), spot, div_yield)?;
    let initial = match trs.initial_level {
        Some(level) => level,
        None if as_of > model.first_reset && !trs.discrete_dividends.is_empty() => {
            return Err(finstack_quant_core::Error::Validation(format!(
                "EquityTRS '{}': as_of {} is after the first reset {} and the \
                 trade carries discrete dividends, so initial_level is required; \
                 substituting the live spot would silently reset accrued \
                 performance to zero",
                trs.id.as_str(),
                as_of,
                model.first_reset
            )));
        }
        None => spot,
    };

    if !initial.is_finite() || initial <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "initial equity price must be finite and positive".to_string(),
        ));
    }

    let params = TotalReturnLegParams {
        schedule: &trs.schedule,
        notional: trs.notional,
        discount_curve_id: trs.financing_leg.discount_curve_id.as_str(),
        include_today: finstack_quant_valuations_core::instruments::Instrument::includes_valuation_date_cashflows(trs),
    };

    Ok((params, model))
}

#[cfg(test)]
mod tests {
    use super::{EquityReturnModel, TrsReturnModel};
    use crate::equity_trs::types::{EquityTotalReturnSwap, TrsDividendSettlement};
    use finstack_quant_core::dates::{Date, DayCount};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::types::CurveId;
    use time::Month;

    fn date(y: i32, m: u8, d: u8) -> Date {
        Date::from_calendar_date(y, Month::try_from(m).expect("month"), d).expect("date")
    }

    #[test]
    fn m17_future_dividend_tax_uses_projected_live_reset() {
        let as_of = date(2025, 1, 1);
        let period_start = date(2025, 2, 1);
        let period_end = date(2025, 3, 1);
        let curve = DiscountCurve::builder("DISC")
            .base_date(as_of)
            .knots([(0.0, 1.0), (1.0, 1.0)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        let market = MarketContext::new()
            .insert(curve)
            .expect("insert market curve");
        let mut trs = EquityTotalReturnSwap::example().expect("TRS");
        trs.financing_leg.discount_curve_id = CurveId::new("DISC");
        trs.discrete_dividends = vec![
            finstack_quant_core::market_data::dividends::DividendEvent::new(
                "div-0",
                date(2025, 2, 15),
                date(2025, 2, 15),
                finstack_quant_core::money::Money::new(
                    5.0,
                    finstack_quant_core::currency::Currency::USD,
                )
                .expect("div money"),
            )
            .expect("div event"),
        ];
        trs.dividend_tax_rate = 0.3;
        let actual = EquityReturnModel::new(&trs, as_of, 120.0, 0.0)
            .expect("model")
            .period_return(
                &super::PeriodReturnInputs {
                    as_of,
                    period_start,
                    period_end,
                    t_start: 31.0 / 365.0,
                    t_end: 59.0 / 365.0,
                },
                &market,
            )
            .expect("return");
        assert!((actual + 0.0125).abs() < 1e-12, "{actual}");
    }

    #[test]
    fn gross_discrete_dividends_offset_the_ex_dividend_price_drop() {
        let period_start = date(2025, 1, 1);
        let period_end = date(2025, 2, 1);

        let disc = DiscountCurve::builder(CurveId::new("DISC"))
            .base_date(period_start)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, 1.0)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");
        let context = MarketContext::new()
            .insert(disc)
            .expect("insert market curve");

        let mut trs = EquityTotalReturnSwap::example().expect("example TRS");
        trs.financing_leg.discount_curve_id = CurveId::new("DISC");
        trs.underlying.div_yield_id = None;
        trs.dividend_tax_rate = 0.0;
        trs.discrete_dividends = vec![
            finstack_quant_core::market_data::dividends::DividendEvent::new(
                "div-0",
                date(2025, 1, 10),
                date(2025, 1, 10),
                finstack_quant_core::money::Money::new(
                    1e16,
                    finstack_quant_core::currency::Currency::USD,
                )
                .expect("div money"),
            )
            .expect("div event"),
            finstack_quant_core::market_data::dividends::DividendEvent::new(
                "div-1",
                date(2025, 1, 11),
                date(2025, 1, 11),
                finstack_quant_core::money::Money::new(
                    1.0,
                    finstack_quant_core::currency::Currency::USD,
                )
                .expect("div money"),
            )
            .expect("div event"),
            finstack_quant_core::market_data::dividends::DividendEvent::new(
                "div-2",
                date(2025, 1, 12),
                date(2025, 1, 12),
                finstack_quant_core::money::Money::new(
                    1.0,
                    finstack_quant_core::currency::Currency::USD,
                )
                .expect("div money"),
            )
            .expect("div event"),
        ];

        let model = EquityReturnModel::new(&trs, period_start, 100.0, 0.0).expect("model");

        let period_return = model
            .period_return(
                &super::PeriodReturnInputs {
                    as_of: period_start,
                    period_start,
                    period_end,
                    t_start: 0.0,
                    t_end: 1.0,
                },
                &context,
            )
            .expect("period return");

        assert_eq!(period_return, 0.0);
    }

    /// DF≠1 pin of the dividend settlement convention: dividends pass through
    /// at FACE at the period end, so under positive rates a gross (tax = 0)
    /// pass-through under-compensates the ex-div forward drop by exactly the
    /// funding carry `D·(1 − df_d/df_pe)` (negative). The flat-curve test
    /// above shows exact neutrality; this one pins the with-rates economics so
    /// a silent convention change (e.g. switching to ex-date reinvestment)
    /// fails loudly.
    #[test]
    fn gross_dividend_period_end_settlement_bears_funding_carry() {
        let period_start = date(2025, 1, 1);
        let div_date = date(2025, 4, 1);
        let period_end = date(2025, 7, 1);

        let disc = DiscountCurve::builder(CurveId::new("DISC"))
            .base_date(period_start)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, 0.951_229_424_500_714)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");
        let context = MarketContext::new()
            .insert(disc)
            .expect("insert market curve");

        let dividend = 5.0;
        let mut with_div = EquityTotalReturnSwap::example().expect("example TRS");
        with_div.financing_leg.discount_curve_id = CurveId::new("DISC");
        with_div.underlying.div_yield_id = None;
        with_div.dividend_tax_rate = 0.0;
        with_div.dividend_settlement = TrsDividendSettlement::AtPeriodEnd;
        with_div.discrete_dividends = vec![
            finstack_quant_core::market_data::dividends::DividendEvent::new(
                "div-0",
                div_date,
                div_date,
                finstack_quant_core::money::Money::new(
                    dividend,
                    finstack_quant_core::currency::Currency::USD,
                )
                .expect("div money"),
            )
            .expect("div event"),
        ];

        let mut no_div = with_div.clone();
        no_div.discrete_dividends = vec![
            finstack_quant_core::market_data::dividends::DividendEvent::new(
                "div-0",
                div_date,
                div_date,
                finstack_quant_core::money::Money::new(
                    0.0,
                    finstack_quant_core::currency::Currency::USD,
                )
                .expect("div money"),
            )
            .expect("div event"),
        ];

        let inputs = super::PeriodReturnInputs {
            as_of: period_start,
            period_start,
            period_end,
            t_start: 0.0,
            t_end: 0.5,
        };
        let ret_with = EquityReturnModel::new(&with_div, period_start, 100.0, 0.0)
            .expect("model")
            .period_return(&inputs, &context)
            .expect("period return with dividend");
        let ret_without = EquityReturnModel::new(&no_div, period_start, 100.0, 0.0)
            .expect("model")
            .period_return(&inputs, &context)
            .expect("period return without dividend");

        // Offline ACT/365F returns at continuous 5% for 181 days.
        // The USD 5 dividend settles 91 days after the forward drops.
        assert!((ret_without - 0.0251044609791251).abs() < 5e-13);
        assert!((ret_with - 0.0244772722396158).abs() < 5e-13);

        let mut on_dividend_date = with_div;
        on_dividend_date.dividend_settlement = TrsDividendSettlement::OnDividendDate;
        let ret_on_dividend_date =
            EquityReturnModel::new(&on_dividend_date, period_start, 100.0, 0.0)
                .expect("model")
                .period_return(&inputs, &context)
                .expect("dividend-date settlement return");
        assert!(
            (ret_on_dividend_date - ret_without).abs() < 1e-12,
            "dividend-date settlement must exactly offset the ex-dividend price drop"
        );
    }

    fn flat_market(as_of: Date, spot: f64) -> MarketContext {
        use finstack_quant_core::market_data::scalars::MarketScalar;

        let disc = DiscountCurve::builder(CurveId::new("USD-OIS"))
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (2.0, 1.0)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");
        MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
            .insert_price(
                "SPX-SPOT",
                MarketScalar::unitless(spot).expect("valid scalar"),
            )
    }

    fn mid_period_trs() -> EquityTotalReturnSwap {
        let mut trs = EquityTotalReturnSwap::example().expect("example TRS");
        trs.underlying.div_yield_id = None;
        trs
    }

    /// The total-return leg must carry spot sensitivity for an in-progress
    /// period: with flat zero rates the current-period return is
    /// `spot / start_fixing - 1`, so bumping spot moves the PV one-for-one.
    #[test]
    fn current_period_return_has_spot_sensitivity() {
        let as_of = date(2024, 2, 15); // inside Q1 of the example schedule
        let mut trs = mid_period_trs();
        trs.past_fixings = vec![(date(2024, 1, 1), 100.0)];

        let pv_base = super::pv_total_return_leg(&trs, &flat_market(as_of, 100.0), as_of)
            .expect("pv at spot 100");
        let pv_up = super::pv_total_return_leg(&trs, &flat_market(as_of, 110.0), as_of)
            .expect("pv at spot 110");

        // Flat zero curve, no dividends: future periods carry zero return and
        // the current period contributes notional * (spot/100 - 1).
        assert!((pv_up.amount() - 500_000.0).abs() < 0.5); // 10% of USD 5m.
        // Realized move at base: spot 100 vs fixing 100 => zero return.
        assert!(
            pv_base.amount().abs() < 1e-6,
            "flat market, spot at fixing: TR leg should be ~0, got {}",
            pv_base.amount()
        );
    }

    /// `initial_level` may anchor the first period when no fixing is recorded.
    #[test]
    fn initial_level_anchors_first_period() {
        let as_of = date(2024, 2, 15);
        let mut trs = mid_period_trs();
        trs.initial_level = Some(100.0);

        let pv = super::pv_total_return_leg(&trs, &flat_market(as_of, 105.0), as_of)
            .expect("pv with initial_level anchor");
        let expected = 250_000.0; // 5% of USD 5m.
        assert!(
            (pv.amount() - expected).abs() < 1e-6 * expected,
            "initial_level anchor must yield realized move 5%: got {}",
            pv.amount()
        );
    }

    /// A forward-starting trade struck at its authored `initial_level` is
    /// long the struck return before its start. With zero rates and no
    /// dividends the first period returns `spot / 100 - 1` and every later
    /// period carries zero, so spot 105 gives 5% of USD 5m.
    #[test]
    fn initial_level_strikes_forward_starting_first_period() {
        let as_of = date(2023, 12, 1); // before the 2024-01-01 schedule start
        let mut trs = mid_period_trs();
        trs.initial_level = Some(100.0);

        let pv = super::pv_total_return_leg(&trs, &flat_market(as_of, 105.0), as_of)
            .expect("forward-start struck pv");
        assert!(
            (pv.amount() - 250_000.0).abs() < 1e-6 * 250_000.0,
            "struck forward start must carry the 5% move: got {}",
            pv.amount()
        );

        // Unstruck, the first period is fully future: spot cancels.
        trs.initial_level = None;
        let unstruck = super::pv_total_return_leg(&trs, &flat_market(as_of, 105.0), as_of)
            .expect("forward-start unstruck pv");
        assert!(unstruck.amount().abs() < 1e-9, "got {}", unstruck.amount());
    }

    /// Pricing inside a period without the period-start level must error,
    /// never silently drop the realized move.
    #[test]
    fn missing_period_start_level_errors() {
        let as_of = date(2024, 2, 15);
        let trs = mid_period_trs(); // no initial_level, no past_fixings

        let err = super::pv_total_return_leg(&trs, &flat_market(as_of, 105.0), as_of)
            .expect_err("missing period-start level");
        assert!(
            err.to_string().contains("period-start fixing")
                || err.to_string().contains("no observed level"),
            "expected period-start level error, got: {err}"
        );
    }

    /// A seasoned trade with discrete dividends must not silently substitute
    /// the live spot for the inception level: the dividend term breaks the
    /// forward-ratio cancellation and would zero the accrued performance.
    #[test]
    fn seasoned_discrete_dividend_trade_requires_initial_level() {
        let as_of = date(2024, 2, 15);
        let mut trs = mid_period_trs();
        trs.past_fixings = vec![(date(2024, 1, 1), 100.0)];
        trs.discrete_dividends = vec![
            finstack_quant_core::market_data::dividends::DividendEvent::new(
                "div-0",
                date(2024, 3, 15),
                date(2024, 3, 15),
                finstack_quant_core::money::Money::new(
                    2.0,
                    finstack_quant_core::currency::Currency::USD,
                )
                .expect("div money"),
            )
            .expect("div event"),
        ];

        let err = super::pv_total_return_leg(&trs, &flat_market(as_of, 105.0), as_of)
            .expect_err("seasoned discrete-dividend trade without initial_level");
        assert!(
            err.to_string().contains("initial_level"),
            "expected initial_level requirement error, got: {err}"
        );

        // Supplying the level prices fine.
        trs.initial_level = Some(100.0);
        super::pv_total_return_leg(&trs, &flat_market(as_of, 105.0), as_of)
            .expect("initial_level supplied");
    }

    /// A new trade priced on its start date has no in-progress period: the
    /// pure-carry path applies and no fixings are required.
    #[test]
    fn new_trade_needs_no_fixings() {
        let as_of = date(2024, 1, 1); // schedule start of the example TRS
        let trs = mid_period_trs();

        let pv = super::pv_total_return_leg(&trs, &flat_market(as_of, 100.0), as_of)
            .expect("new trade prices without fixings");
        // Flat zero curve, no dividends: all forward-ratio returns are zero.
        assert!(
            pv.amount().abs() < 1e-9,
            "flat-market new trade TR leg should be ~0, got {}",
            pv.amount()
        );
    }

    #[test]
    fn continuous_dividend_has_zero_arbitrage_leak_at_zero_tax() {
        let as_of = date(2025, 1, 1);
        let period_start = date(2025, 1, 1);
        let period_end = date(2026, 1, 1);
        let q = 0.05_f64;
        let disc = DiscountCurve::builder("DISC")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (2.0, 0.923_116_346_386_635_8)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");
        let context = MarketContext::new().insert(disc).expect("curve");

        let mut trs = EquityTotalReturnSwap::example().expect("TRS");
        trs.financing_leg.discount_curve_id = CurveId::new("DISC");
        trs.dividend_tax_rate = 0.0;

        let inputs = super::PeriodReturnInputs {
            as_of,
            period_start,
            period_end,
            t_start: 0.0,
            t_end: 1.0,
        };
        let total_return = EquityReturnModel::new(&trs, as_of, 100.0, q)
            .expect("model")
            .period_return(&inputs, &context)
            .expect("period return");

        let expected = 0.040_810_774_192_388_2; // One year at continuous 4%.
        assert!(
            (total_return - expected).abs() < 1e-12,
            "gross continuous dividend return ({total_return}) must equal funding growth ({expected})"
        );
    }

    #[test]
    fn completed_unpaid_continuous_period_pays_no_extra_dividend_under_on_dividend_date() {
        let period_start = date(2025, 1, 1);
        let period_end = date(2025, 4, 1);
        let as_of = date(2025, 4, 3);
        let disc = DiscountCurve::builder("DISC")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, 0.96)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");
        let context = MarketContext::new().insert(disc).expect("curve");

        let mut trs = EquityTotalReturnSwap::example().expect("TRS");
        trs.financing_leg.discount_curve_id = CurveId::new("DISC");
        trs.dividend_tax_rate = 0.25;
        trs.dividend_settlement = TrsDividendSettlement::OnDividendDate;
        trs.past_fixings = vec![(period_start, 100.0), (period_end, 102.0)];

        let inputs = super::PeriodReturnInputs {
            as_of,
            period_start,
            period_end,
            t_start: -92.0 / 365.0,
            t_end: -2.0 / 365.0,
        };
        let ret = EquityReturnModel::new(&trs, as_of, 103.0, 0.04)
            .expect("model")
            .period_return(&inputs, &context)
            .expect("period return");
        assert!(
            (ret - 0.02).abs() < 1e-12,
            "OnDividendDate completed period should only realize price return 0.02, got {ret}"
        );
    }

    #[test]
    fn discrete_dividend_branch_rejects_non_positive_forward_start() {
        let as_of = date(2025, 1, 1);
        let period_start = date(2025, 2, 1);
        let period_end = date(2025, 3, 1);
        let context = MarketContext::new()
            .insert(
                DiscountCurve::builder("DISC")
                    .base_date(as_of)
                    .day_count(DayCount::Act365F)
                    .knots([(0.0, 1.0), (1.0, 1.0)])
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("curve"),
            )
            .expect("insert curve");
        let mut trs = EquityTotalReturnSwap::example().expect("TRS");
        trs.financing_leg.discount_curve_id = CurveId::new("DISC");
        trs.discrete_dividends = vec![
            finstack_quant_core::market_data::dividends::DividendEvent::new(
                "div-0",
                date(2025, 1, 15),
                date(2025, 1, 15),
                finstack_quant_core::money::Money::new(
                    200.0,
                    finstack_quant_core::currency::Currency::USD,
                )
                .expect("div money"),
            )
            .expect("div event"),
        ];

        let err = EquityReturnModel::new(&trs, as_of, 100.0, 0.0)
            .expect("model")
            .period_return(
                &super::PeriodReturnInputs {
                    as_of,
                    period_start,
                    period_end,
                    t_start: 31.0 / 365.0,
                    t_end: 59.0 / 365.0,
                },
                &context,
            )
            .expect_err("negative fwd_start must fail");
        assert!(err.to_string().contains("finite and positive"), "{err}");
    }
}
