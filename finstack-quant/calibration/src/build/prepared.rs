//! Prepared quote envelopes for calibration pipelines.

use crate::build::cds::build_cds_instrument;
use crate::build::rates::{build_deposit, build_fra, build_future, build_swap, swap_payment_span};
use crate::build::xccy::build_xccy_instrument;
use crate::build::{CreditBuildCtx, RatesBuildCtx, XccyBuildCtx};
use crate::quotes::CdsQuote;
use crate::quotes::RateQuote;
use crate::quotes::XccyQuote;
use finstack_quant_cashflows::builder::{FloatingLegCompounding, build_periods};
use finstack_quant_core::Result;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DayCount, DayCountContext, adjust, calendar_by_id_strict,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::math::units::ONE_BASIS_POINT;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::pricing::overnight::{
    adjust_overnight_accrual_boundaries, resolve_overnight_fixing_calendar,
};
use finstack_quant_valuations_core::instruments::{Instrument, PayReceive};
use finstack_quant_valuations_rates::deposit::Deposit;
use finstack_quant_valuations_rates::irs::InterestRateSwap;
use std::fmt;
use std::sync::Arc;

/// Precompiled single-curve compounded-in-arrears (`lookback_days == 0`) OIS swap
/// evaluator for calibration residual and Jacobian hot loops.
///
/// Exploits the exact telescoping identity `∏ DF(d_i)/DF(d_{i+1}) = DF(start)/DF(end)`
/// when every future fixing starts strictly after `compiled_as_of` and there is
/// no separate forward curve or fixing override.
struct CompiledOisSwap {
    compiled_as_of: Date,
    curve_id: CurveId,
    side: PayReceive,
    notional: f64,
    spread: f64,
    /// Future fixed-leg `(payment_date, unsigned_amount)` flows.
    fixed_flows: Vec<(Date, f64)>,
    float_coupons: Vec<CompiledCoupon>,
}

/// One future floating coupon.
struct CompiledCoupon {
    /// First and last fixing dates in the coupon. The fixings between them telescope.
    fixing_start: Date,
    fixing_end: Date,
    /// Fixings cut by a coupon date on which the index is not published: value
    /// start, value end and the share of the fixing's days inside the coupon.
    cut_fixings: Vec<(Date, Date, f64)>,
    payment_date: Date,
    accrual_yf: f64,
}

impl CompiledOisSwap {
    fn try_compile(swap: &InterestRateSwap, as_of: Date) -> Result<Option<Self>> {
        let fixed = &swap.fixed_leg;
        let float = &swap.float_leg;
        if fixed.payment_lag_days < 0
            || float.payment_lag_days < 0
            || float.reset_lag_days < 0
            || float.discount_curve_id != fixed.discount_curve_id
            || float.forward_curve_id != fixed.discount_curve_id
            || swap
                .scenario_pricing_overrides
                .scenario_price_shock_decimal
                .is_some_and(|shock| shock != 0.0)
            || !matches!(
                float.compounding,
                FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 }
            )
        {
            return Ok(None);
        }
        let notional = swap.notional.amount();
        let fixed_rate = fixed.rate.as_f64();
        let spread = float.spread_bp.as_f64() * ONE_BASIS_POINT;
        if !notional.is_finite() || !fixed_rate.is_finite() || !spread.is_finite() {
            return Ok(None);
        }
        let cal_id = float
            .fixing_calendar_id
            .as_deref()
            .or(float.calendar_id.as_deref());
        let cal = resolve_overnight_fixing_calendar(
            cal_id,
            swap.notional.currency(),
            &format!("compounded RFR swap '{}'", swap.id),
        )?;
        let fixed_sched = build_periods(fixed.schedule_params(swap.adjust_fixed_accrual_dates))?;
        let mut fixed_flows = Vec::with_capacity(fixed_sched.len());
        for period in fixed_sched {
            if period.get_payment_date() > as_of {
                fixed_flows.push((
                    period.get_payment_date(),
                    notional * fixed_rate * period.get_accrual_year_fraction(),
                ));
            }
        }
        let float_sched = build_periods(float.schedule_params(
            float.calendar_or_weekends(),
            None,
            swap.adjust_float_accrual_dates,
        ))?;
        let accrual_calendar = calendar_by_id_strict(float.calendar_or_weekends())?;
        let final_period_end = float_sched.last().map(|p| p.get_accrual_end());
        let mut float_coupons = Vec::with_capacity(float_sched.len());
        for period in float_sched {
            if period.get_payment_date() <= as_of {
                continue;
            }
            let (accrual_start, accrual_end) = adjust_overnight_accrual_boundaries(
                period.get_accrual_start(),
                period.get_accrual_end(),
                float.business_day_convention,
                accrual_calendar,
            )?;
            if accrual_end <= accrual_start {
                continue;
            }
            let first_value_start = adjust(accrual_start, BusinessDayConvention::Preceding, cal)?;
            let fixing_start = adjust(accrual_start, BusinessDayConvention::Following, cal)?;
            let fixing_end = adjust(accrual_end, BusinessDayConvention::Preceding, cal)?;
            let last_value_end = adjust(accrual_end, BusinessDayConvention::Following, cal)?;
            if first_value_start <= as_of || fixing_end < fixing_start {
                return Ok(None);
            }
            let share = |inside: time::Duration, whole: time::Duration| {
                inside.whole_days() as f64 / whole.whole_days() as f64
            };
            let mut cut_fixings = Vec::new();
            if first_value_start < accrual_start {
                cut_fixings.push((
                    first_value_start,
                    fixing_start,
                    share(
                        fixing_start - accrual_start,
                        fixing_start - first_value_start,
                    ),
                ));
            }
            if accrual_end < last_value_end {
                cut_fixings.push((
                    fixing_end,
                    last_value_end,
                    share(accrual_end - fixing_end, last_value_end - fixing_end),
                ));
            }
            // Other day counts do not weigh a fixing by its calendar days alone.
            if !cut_fixings.is_empty()
                && !matches!(float.day_count, DayCount::Act360 | DayCount::Act365F)
            {
                return Ok(None);
            }
            let coupon_period = if float.day_count == DayCount::Act365L {
                (period.get_accrual_start(), period.get_accrual_end())
            } else {
                (accrual_start, accrual_end)
            };
            let ctx = DayCountContext {
                calendar: Some(cal),
                frequency: Some(float.frequency),
                coupon_period: Some(coupon_period),
                end_is_termination_date: Some(Some(period.get_accrual_end()) == final_period_end),
                ..DayCountContext::default()
            };
            let accrual_yf = float
                .day_count
                .year_fraction(accrual_start, accrual_end, ctx)?;
            if !accrual_yf.is_finite() || accrual_yf <= 0.0 {
                return Ok(None);
            }
            float_coupons.push(CompiledCoupon {
                fixing_start,
                fixing_end,
                cut_fixings,
                payment_date: period.get_payment_date(),
                accrual_yf,
            });
        }
        if float_coupons.is_empty() {
            return Ok(None);
        }
        Ok(Some(Self {
            compiled_as_of: as_of,
            curve_id: fixed.discount_curve_id.clone(),
            side: swap.side,
            notional,
            spread,
            fixed_flows,
            float_coupons,
        }))
    }

    fn pv_raw(&self, context: &MarketContext, as_of: Date) -> Option<Result<f64>> {
        if self.compiled_as_of != as_of || context.get_forward(self.curve_id.as_str()).is_ok() {
            return None;
        }
        let disc = context.get_discount(self.curve_id.as_str()).ok()?;
        let eval = || -> Result<f64> {
            let df_as_of = disc.df_on_date(as_of)?;
            if !df_as_of.is_finite() || df_as_of <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Invalid discount factor on valuation date {as_of}: {df_as_of}"
                )));
            }
            let mut fixed_pv = NeumaierAccumulator::new();
            for &(pay_date, amount) in &self.fixed_flows {
                let df_pay = disc.df_on_date(pay_date)? / df_as_of;
                fixed_pv.add(amount * df_pay)?;
            }
            // Simple growth over `start..end`, the product of its daily fixings.
            let growth = |start: Date, end: Date, df_start: f64, df_end: f64| {
                let rel_df = df_end / df_start;
                if !rel_df.is_finite() || rel_df <= 0.0 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "Overnight discount identity requires a positive DF ratio for \
                         {start} -> {end}, got {rel_df}"
                    )));
                }
                Ok(1.0 / rel_df)
            };
            let mut float_pv = NeumaierAccumulator::new();
            let mut prev_end: Option<(Date, f64)> = None;
            for coupon in &self.float_coupons {
                let (start, end) = (coupon.fixing_start, coupon.fixing_end);
                let df_start = match prev_end {
                    Some((d, df)) if d == start => df,
                    _ => disc.df_on_date(start)?,
                };
                let df_end = disc.df_on_date(end)?;
                prev_end = Some((end, df_end));
                let mut factor = growth(start, end, df_start, df_end)?;
                for &(start, end, share) in &coupon.cut_fixings {
                    let whole = growth(start, end, disc.df_on_date(start)?, disc.df_on_date(end)?)?;
                    factor *= 1.0 + share * (whole - 1.0);
                }
                let amount = self.notional * (factor - 1.0)
                    + self.notional * self.spread * coupon.accrual_yf;
                let df_pay = if coupon.payment_date == end {
                    df_end / df_as_of
                } else {
                    disc.df_on_date(coupon.payment_date)? / df_as_of
                };
                float_pv.add(amount * df_pay)?;
            }
            let fixed = fixed_pv.get_total()?;
            let floating = float_pv.get_total()?;
            Ok(match self.side {
                PayReceive::Pay => floating - fixed,
                PayReceive::Receive => fixed - floating,
            })
        };
        Some(eval())
    }
}

/// A quote accompanied by its constructed instrument and precomputed time pillar.
///
/// This structure is the primary input for calibration solvers. It decouples the solver
/// from the details of quote parsing, convention resolution, and instrument construction.
/// The precomputed `pillar_time` allows solvers to efficiently sort and group quotes by
/// maturity without recalculating time-to-maturity for each iteration.
///
/// # Invariants
///
/// - `pillar_time` is calculated using the day-count convention chosen by the calibration target
/// - `pillar_date` corresponds to the maturity date of the instrument's pillar
/// - `instrument` is fully configured and ready for pricing
///
/// # Note
///
/// This is ephemeral and valid only for the `as_of` date used during construction.
/// If the valuation date changes, a new `PreparedQuote` must be created.
#[derive(Clone)]
pub(crate) struct PreparedQuote<Q> {
    /// The original market quote.
    ///
    /// Stored as `Arc` to allow sharing across multiple solver iterations without cloning.
    pub(crate) quote: Arc<Q>,
    /// The constructed instrument, fully configured for pricing.
    ///
    /// The instrument is ready to be priced and includes all necessary curve references,
    /// dates, and market conventions resolved from the quote.
    pub(crate) instrument: Arc<dyn Instrument>,
    /// The maturity date of the pillar (used for sorting / time axis).
    ///
    /// This is the resolved maturity date from the quote's pillar (either from a tenor
    /// calculation or a direct date specification).
    pub(crate) pillar_date: Date,
    /// The time-to-maturity of the pillar (in years), precomputed for the solver.
    ///
    /// This value is calculated once during construction and reused by calibration solvers
    /// for sorting, grouping, and time-axis calculations.
    pub(crate) pillar_time: f64,
    /// Optional precompiled evaluator for eligible single-curve OIS swaps.
    compiled_ois_swap: Option<Arc<CompiledOisSwap>>,
}

impl<Q: fmt::Debug> fmt::Debug for PreparedQuote<Q> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PreparedQuote")
            .field("quote", &self.quote)
            .field("pillar_date", &self.pillar_date)
            .field("pillar_time", &self.pillar_time)
            .field("instrument", &"<Instrument>")
            .finish()
    }
}

impl<Q> PreparedQuote<Q> {
    /// Create a new prepared quote.
    ///
    /// # Arguments
    ///
    /// * `quote` - The original market quote (wrapped in `Arc` for sharing)
    /// * `instrument` - The constructed instrument ready for pricing
    /// * `pillar_date` - The resolved maturity date of the pillar
    /// * `pillar_time` - The time-to-maturity in years, calculated from `as_of` to `pillar_date`
    pub(crate) fn new(
        quote: Arc<Q>,
        instrument: Arc<dyn Instrument>,
        pillar_date: Date,
        pillar_time: f64,
    ) -> Self {
        Self {
            quote,
            instrument,
            pillar_date,
            pillar_time,
            compiled_ois_swap: None,
        }
    }
}

impl PreparedQuote<RateQuote> {
    /// A swap with externally fixed projections and only one cash date cannot constrain
    /// discounting: its PV is a constant net cash amount times one positive factor.
    pub(crate) fn require_discount_cash_dates(&self) -> Result<()> {
        if let Some(swap) =
            self.instrument
                .as_any()
                .downcast_ref::<finstack_quant_valuations_rates::irs::InterestRateSwap>()
        {
            let (first, last) = swap_payment_span(swap)?;
            if first == last {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Independently projected swap {} has one payment date {first} and cannot identify a discount knot",
                    self.quote.id()
                )));
            }
        }
        Ok(())
    }

    /// Compute the unrounded present value for solver residual evaluation.
    ///
    /// Deposit quotes bypass `Decimal`/`Money` rounding via [`Deposit::npv_raw`].
    pub(crate) fn calibration_value_raw(
        &self,
        context: &MarketContext,
        as_of: Date,
    ) -> Result<f64> {
        if matches!(self.quote.as_ref(), RateQuote::Deposit { .. })
            && let Some(deposit) = self.instrument.as_any().downcast_ref::<Deposit>()
        {
            return deposit.npv_raw(context, as_of);
        }
        if let Some(compiled) = self.compiled_ois_swap.as_deref()
            && let Some(result) = compiled.pv_raw(context, as_of)
        {
            return result;
        }
        self.instrument.value_raw(context, as_of)
    }
}

/// Prepare the rate quotes of one calibration step, in order.
pub(crate) fn prepare_rate_quotes(
    quotes: Vec<RateQuote>,
    ctx: &RatesBuildCtx,
    curve_day_count: DayCount,
) -> Result<Vec<PreparedQuote<RateQuote>>> {
    if quotes.is_empty() {
        return Err(finstack_quant_core::Error::Input(
            finstack_quant_core::InputError::TooFewPoints,
        ));
    }
    quotes
        .into_iter()
        .map(|quote| prepare_rate_quote(quote, ctx, curve_day_count))
        .collect()
}

/// Prepare a rate quote into an instrument + pillar time.
pub(crate) fn prepare_rate_quote(
    quote: RateQuote,
    ctx: &RatesBuildCtx,
    curve_day_count: DayCount,
) -> Result<PreparedQuote<RateQuote>> {
    tracing::debug!(quote_id = %quote.id(), "building rate instrument");
    let as_of = ctx.as_of;
    // A dated FRA or future must still have a benchmark fixing to observe.
    let (instrument, pillar_date, live): (Arc<dyn Instrument>, Date, bool) = match &quote {
        RateQuote::Deposit {
            id,
            index,
            pillar,
            rate,
        } => {
            let deposit = build_deposit(id, index, pillar, *rate, ctx)?;
            let maturity = deposit.maturity;
            (Arc::new(deposit), maturity, true)
        }
        RateQuote::Fra {
            id,
            index,
            start,
            end,
            rate,
        } => {
            let fra = build_fra(id, index, (start, end), *rate, ctx)?;
            let maturity = fra.maturity;
            let live = fra.start_date > as_of && fra.resolved_fixing_date()? >= as_of;
            (Arc::new(fra), maturity, live)
        }
        RateQuote::Futures {
            id,
            contract,
            expiry,
            price,
            convexity_adjustment,
        } => {
            let future = build_future(id, contract, *expiry, *price, *convexity_adjustment, ctx)?;
            let (fixing, _, period_end) = future.resolve_dates()?;
            let live = future.terms.last_trading_date >= as_of
                && (future.compounding != FloatingLegCompounding::Simple || fixing >= as_of);
            (Arc::new(future), period_end, live)
        }
        RateQuote::Swap {
            id,
            index,
            pillar,
            rate,
            spread_decimal,
        } => {
            let swap = build_swap(id, index, pillar, *rate, *spread_decimal, ctx)?;
            let (_, last_payment) = swap_payment_span(&swap)?;
            (Arc::new(swap), last_payment, true)
        }
    };
    if pillar_date <= as_of || !live {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Rate quote {} cannot identify a live curve pillar at {pillar_date} on {as_of}",
            quote.id()
        )));
    }
    let pillar_time =
        curve_day_count.year_fraction(as_of, pillar_date, DayCountContext::default())?;
    let compiled_ois_swap = match instrument.as_any().downcast_ref::<InterestRateSwap>() {
        Some(swap) => CompiledOisSwap::try_compile(swap, as_of)?.map(Arc::new),
        None => None,
    };
    let mut prepared = PreparedQuote::new(Arc::new(quote), instrument, pillar_date, pillar_time);
    prepared.compiled_ois_swap = compiled_ois_swap;
    Ok(prepared)
}

/// The production instrument of one rate quote.
#[cfg(test)]
pub(crate) fn build_rate_instrument(
    quote: &RateQuote,
    ctx: &RatesBuildCtx,
) -> Result<Arc<dyn Instrument>> {
    prepare_rate_quote(quote.clone(), ctx, DayCount::Act365F).map(|prepared| prepared.instrument)
}

/// Prepare an XCCY basis-swap quote into an instrument + pillar time.
///
/// Uses the pair convention (registered via `XccyConventionId`) to construct the
/// underlying [`finstack_quant_valuations_rates::xccy_swap::XccySwap`]. The pillar date is
/// the last contractual foreign payment date, including any final principal. The convention's
/// `notional_exchange` field determines whether the resulting swap is fixed-notional
/// or `MtmResetting` — G10 pairs default to MtM-resetting per dealer convention.
pub(crate) fn prepare_xccy_quote(
    quote: XccyQuote,
    build_ctx: &XccyBuildCtx,
    curve_day_count: DayCount,
) -> Result<PreparedQuote<XccyQuote>> {
    let instrument = build_xccy_instrument(&quote, build_ctx)?;
    let maturity_date = instrument.get_leg_last_cash_date(&instrument.leg1)?;
    let instrument_arc: Arc<dyn Instrument> = Arc::new(instrument);
    let pillar_time = curve_day_count.year_fraction(
        build_ctx.as_of,
        maturity_date,
        DayCountContext::default(),
    )?;

    Ok(PreparedQuote::new(
        Arc::new(quote),
        instrument_arc,
        maturity_date,
        pillar_time,
    ))
}

/// Prepare a CDS quote into an instrument + pillar time.
pub(crate) fn prepare_cds_quote(
    quote: CdsQuote,
    build_ctx: &CreditBuildCtx,
    day_count: DayCount,
) -> Result<PreparedQuote<CdsQuote>> {
    let instrument = build_cds_instrument(&quote, build_ctx)?;
    let maturity_date = instrument.premium_leg.end;
    let instrument: Arc<dyn Instrument> = Arc::new(instrument);

    let pillar_time =
        day_count.year_fraction(build_ctx.as_of, maturity_date, DayCountContext::default())?;

    Ok(PreparedQuote::new(
        Arc::new(quote),
        instrument,
        maturity_date,
        pillar_time,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quotes::RateQuote;
    use crate::quotes::{Pillar, QuoteId};
    use time::Month;

    #[test]
    fn prepare_rate_quote_uses_future_period_end_as_pillar() {
        let as_of = Date::from_calendar_date(2025, Month::January, 10).expect("valid date");
        let ctx = RatesBuildCtx::new(as_of, 1_000_000.0, "USD-OIS", "USD-SOFR");

        let quote = RateQuote::Futures {
            id: QuoteId::new("USD-FUT-SEP25"),
            contract: "SR3".into(),
            expiry: Date::from_calendar_date(2025, Month::December, 16).expect("valid expiry"),
            price: 96.50,
            convexity_adjustment: 0.0,
        };

        let prepared =
            prepare_rate_quote(quote, &ctx, DayCount::Act365F).expect("prepared futures quote");

        let future = prepared
            .instrument
            .as_any()
            .downcast_ref::<finstack_quant_valuations_rates::ir_future::InterestRateFuture>()
            .expect("expected interest rate future");

        assert_eq!(
            prepared.pillar_date,
            future.period_end.expect("future period_end")
        );
        assert_eq!(
            future.period_start,
            Some(Date::from_calendar_date(2025, Month::September, 17).expect("valid start"))
        );
        assert_eq!(
            future.period_end,
            Some(Date::from_calendar_date(2025, Month::December, 17).expect("valid end"))
        );
    }

    #[test]
    fn prepare_rate_quote_uses_swap_end_as_pillar() {
        let as_of = Date::from_calendar_date(2025, Month::January, 10).expect("valid date");
        let ctx = RatesBuildCtx::new(as_of, 1_000_000.0, "USD-OIS", "USD-SOFR");

        let quote = RateQuote::Swap {
            id: QuoteId::new("USD-SOFR-OIS-SWAP-5Y"),
            index: finstack_quant_core::types::IndexId::new("USD-SOFR-OIS"),
            pillar: crate::quotes::Pillar::Tenor(
                finstack_quant_core::dates::Tenor::new(
                    5,
                    finstack_quant_core::dates::TenorUnit::Years,
                )
                .expect("valid tenor fixture"),
            ),
            rate: 0.0450,
            spread_decimal: None,
        };

        let prepared =
            prepare_rate_quote(quote, &ctx, DayCount::Act365F).expect("prepared swap quote");

        assert!(
            prepared.pillar_time > 4.0,
            "5Y swap pillar time should be > 4.0, got {}",
            prepared.pillar_time
        );
        assert!(
            prepared.pillar_date > as_of,
            "swap pillar date should be after as_of"
        );
    }

    #[test]
    fn prepare_cds_quote_uses_resolved_imm_maturity_as_pillar() {
        let as_of = Date::from_calendar_date(2024, Month::January, 2).expect("valid date");
        let ctx = CreditBuildCtx::new(as_of, 10_000_000.0, "USD-OIS", "ABC-CORP");

        let explicit_maturity =
            Date::from_calendar_date(2026, Month::June, 20).expect("valid maturity");
        let quote = CdsQuote::CdsParSpread {
            id: QuoteId::new("CDS-TEST-IMM"),
            entity: "Test Corp".to_string(),
            convention: finstack_quant_valuations_core::market::conventions::ids::CdsConventionKey {
                currency: finstack_quant_core::currency::Currency::USD,
                doc_clause:
                    finstack_quant_valuations_core::market::conventions::ids::CdsDocClause::IsdaNa,
            },
            pillar: Pillar::Date(explicit_maturity),
            spread_bp: 100.0,
            recovery_rate: 0.40,
        };

        let prepared =
            prepare_cds_quote(quote, &ctx, DayCount::Act365F).expect("prepared CDS quote");

        assert_eq!(prepared.pillar_date, explicit_maturity);
        assert!(prepared.pillar_time > 2.0);
    }

    #[test]
    fn compiled_ois_swap_matches_production_and_rejects_ineligible_terms() {
        use finstack_quant_core::dates::BusinessDayConvention;
        use finstack_quant_core::market_data::term_structures::DiscountCurve;

        let as_of = Date::from_calendar_date(2025, Month::January, 10).expect("valid date");
        let ctx = RatesBuildCtx::new(as_of, 1_000_000.0, "USD-OIS", "USD-OIS");
        let quote = RateQuote::Swap {
            id: QuoteId::new("USD-SOFR-OIS-SWAP-2Y"),
            index: finstack_quant_core::types::IndexId::new("USD-SOFR-OIS"),
            pillar: Pillar::Tenor(
                finstack_quant_core::dates::Tenor::new(
                    2,
                    finstack_quant_core::dates::TenorUnit::Years,
                )
                .expect("valid tenor"),
            ),
            rate: 0.0450,
            spread_decimal: Some(0.0025),
        };
        let prepared =
            prepare_rate_quote(quote, &ctx, DayCount::Act365F).expect("prepared ois swap");
        let base_swap = prepared
            .instrument
            .as_any()
            .downcast_ref::<InterestRateSwap>()
            .expect("expected IRS")
            .clone();

        let disc = DiscountCurve::flat("USD-OIS", as_of, 0.042, DayCount::Act365F).expect("curve");
        let market = MarketContext::new().insert(disc).expect("market");

        // Eligible swap with nonzero spread and payment lag compiles and matches production PV.
        let mut eligible = base_swap;
        eligible.float_leg.payment_lag_days = 2;
        eligible.fixed_leg.payment_lag_days = 2;
        let compiled = CompiledOisSwap::try_compile(&eligible, as_of)
            .expect("compile ok")
            .expect("eligible OIS swap must compile");
        let fast_pv = compiled
            .pv_raw(&market, as_of)
            .expect("fast path active")
            .expect("fast pv ok");
        let prod_pv = eligible.value_raw(&market, as_of).expect("prod pv ok");
        assert!(
            (fast_pv - prod_pv).abs() < 1e-6,
            "fast_pv={fast_pv} != prod_pv={prod_pv}"
        );

        // Lookback > 0 must decline.
        let mut lookback = eligible.clone();
        lookback.float_leg.compounding =
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 2 };
        assert!(
            CompiledOisSwap::try_compile(&lookback, as_of)
                .expect("ok")
                .is_none()
        );

        // Historical accrual starting on/before as_of must decline.
        assert!(
            CompiledOisSwap::try_compile(&eligible, eligible.float_leg.start)
                .expect("ok")
                .is_none()
        );

        // Separate forward curve must decline.
        let mut two_curve = eligible.clone();
        two_curve.float_leg.forward_curve_id = CurveId::new("USD-SOFR-FWD");
        assert!(
            CompiledOisSwap::try_compile(&two_curve, as_of)
                .expect("ok")
                .is_none()
        );

        // Nonzero scenario price shock must decline.
        let mut shocked = eligible.clone();
        shocked
            .scenario_pricing_overrides
            .scenario_price_shock_decimal = Some(0.01);
        assert!(
            CompiledOisSwap::try_compile(&shocked, as_of)
                .expect("ok")
                .is_none()
        );

        // An unadjusted weekend boundary cuts a fixing at each end.
        let mut weekend = eligible;
        weekend.adjust_float_accrual_dates = false;
        weekend.float_leg.business_day_convention = BusinessDayConvention::Unadjusted;
        weekend.float_leg.start =
            Date::from_calendar_date(2025, Month::January, 18).expect("saturday");
        weekend.float_leg.end = Date::from_calendar_date(2026, Month::January, 18).expect("sunday");
        let fast_pv = CompiledOisSwap::try_compile(&weekend, as_of)
            .expect("compile ok")
            .expect("cut fixings compile")
            .pv_raw(&market, as_of)
            .expect("fast path active")
            .expect("fast pv ok");
        let prod_pv = weekend.value_raw(&market, as_of).expect("prod pv ok");
        assert!(
            (fast_pv - prod_pv).abs() < 1e-6,
            "fast_pv={fast_pv} != prod_pv={prod_pv}"
        );

        // Friday's fixing covers the Saturday start, so it is history from Friday on.
        let friday = Date::from_calendar_date(2025, Month::January, 17).expect("friday");
        assert!(
            CompiledOisSwap::try_compile(&weekend, friday)
                .expect("ok")
                .is_none()
        );
        // 30/360 does not weigh a cut fixing by its calendar days.
        weekend.float_leg.day_count = DayCount::Thirty360;
        assert!(
            CompiledOisSwap::try_compile(&weekend, as_of)
                .expect("ok")
                .is_none()
        );
    }

    /// SOFR is not published on Good Friday, when New York is open, so a coupon date
    /// there cuts a fixing in two. Offline exact-decimal PVs of a pay-fixed 4.10%
    /// swap on a flat 4% curve: one ends there, one crosses it, one starts there.
    #[test]
    fn a_sofr_quote_with_a_good_friday_coupon_date_keeps_the_fast_route() {
        use finstack_quant_core::market_data::term_structures::DiscountCurve;

        for (as_of, tenor, expected) in [
            (
                time::macros::date!(2026 - 03 - 24),
                "1Y",
                -728.425_227_985_707,
            ),
            (
                time::macros::date!(2026 - 03 - 24),
                "2Y",
                -1_427.947_041_535_973,
            ),
            (
                time::macros::date!(2026 - 04 - 01),
                "1Y",
                -728.069_840_325_715,
            ),
        ] {
            let ctx = RatesBuildCtx::new(as_of, 1_000_000.0, "USD-OIS", "USD-OIS");
            let curve =
                DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("curve");
            let market = MarketContext::new().insert(curve).expect("market");
            let quote = RateQuote::Swap {
                id: QuoteId::new("USD-SOFR-OIS-SWAP"),
                index: finstack_quant_core::types::IndexId::new("USD-SOFR-OIS"),
                pillar: Pillar::Tenor(tenor.parse().expect("valid tenor")),
                rate: 0.0410,
                spread_decimal: None,
            };
            let prepared =
                prepare_rate_quote(quote, &ctx, DayCount::Act365F).expect("prepared quote");
            assert!(prepared.compiled_ois_swap.is_some(), "{as_of} {tenor}");
            let value = prepared
                .calibration_value_raw(&market, as_of)
                .expect("quote value");
            assert!((value - expected).abs() < 1e-7, "{as_of} {tenor}: {value}");
        }
    }
}
