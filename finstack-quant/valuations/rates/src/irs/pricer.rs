//! Interest Rate Swap pricing implementation.
//!
//! Provides NPV calculation for vanilla IRS and OIS swaps using multi-curve
//! pricing framework (separate discount and forward curves).
//!
//! # Numerical Stability
//!
//! All PV summations use Neumaier compensated summation to minimize floating-point
//! rounding errors, which is critical for long-dated swaps (30Y+) with many
//! periods. This ensures deterministic, accurate results across platforms.
//!
//! # Shared Infrastructure
//!
//! Leg specifications live in [`crate::swap_legs`], while fixed and floating
//! cashflow schedules are built by [`crate::irs::cashflow`] on top of
//! `finstack-quant-cashflows` and [`finstack_quant_valuations_core::instruments::pricing::overnight`].
//!
//! # References
//!
//! - Hull, J. C. (2018). *Options, Futures, and Other Derivatives*. Chapter 7. `docs/REFERENCES.md#hull-options-futures`
//! - Kahan, W. (1965). "Further Remarks on Reducing Truncation Errors." `docs/REFERENCES.md#kahan-1965`

use crate::irs::InterestRateSwap;
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::{Instrument, PayReceive};
use finstack_quant_valuations_core::metrics::{MetricContext, MetricId, MetricSeed};
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, PricingErrorContext, expect_inst,
};
use finstack_quant_valuations_core::results::ValuationResult;
use std::sync::Arc;

use finstack_quant_cashflows::builder::FloatingLegCompounding;

/// Unsigned leg values retained by the discounting model for this request.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct LegValues {
    pub(super) fixed: f64,
    pub(super) floating: f64,
    pub(super) annuity: f64,
}

impl LegValues {
    fn net(self, side: PayReceive) -> f64 {
        match side {
            PayReceive::Pay => self.floating - self.fixed,
            PayReceive::Receive => self.fixed - self.floating,
        }
    }
}

impl MetricSeed for LegValues {
    fn seed(&self, context: &mut MetricContext) {
        context.set_ext(*self);
    }
}

/// Use the ordinary raw and PV kernels unless enrichment needs the leg breakdown.
pub(crate) struct IrsPricer;

impl Pricer for IrsPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::Irs, ModelKey::Discounting)
    }

    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        self.price_for_metrics_dyn(instrument, market, as_of, &[])
    }

    fn price_for_metrics_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
        metrics: &[MetricId],
    ) -> std::result::Result<ValuationResult, PricingError> {
        let swap = expect_inst::<InterestRateSwap>(instrument, InstrumentType::Irs)?;
        let retain = metrics.contains(&MetricId::Annuity)
            || metrics.contains(&MetricId::ParRate)
            || metrics.contains(&MetricId::PvFixed)
            || metrics.contains(&MetricId::PvFloat);
        let map_error = |error| {
            PricingError::from_core(
                error,
                PricingErrorContext::from_instrument(swap).model(ModelKey::Discounting),
            )
        };
        let legs = compute_legs(swap, market, as_of, retain).map_err(map_error)?;
        let pv = Money::from_model_value(legs.net(swap.side), swap.notional.currency())
            .map_err(map_error)?;
        let mut result = ValuationResult::stamped(swap.id(), as_of, pv);
        if let Some(details) = swap.valuation_details(market, as_of) {
            result = result.with_details(details);
        }
        if retain {
            result = result.with_metric_seed(Arc::new(legs));
        }
        Ok(result)
    }

    fn price_raw_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<f64, PricingError> {
        let swap = expect_inst::<InterestRateSwap>(instrument, InstrumentType::Irs)?;
        swap.base_value_raw(market, as_of).map_err(|error| {
            PricingError::from_core(
                error,
                PricingErrorContext::from_instrument(swap).model(ModelKey::Discounting),
            )
        })
    }
}

impl InterestRateSwap {
    /// Returns true if this swap is configured as *single-curve* compounded RFR:
    /// compounded-in-arrears and the floating index id matches the discount curve id.
    ///
    /// Note: this does **not** imply the OIS identity fast path is valid; lookback
    /// and observation shift can still require full daily compounding logic.
    pub(crate) fn is_single_curve_ois(&self) -> bool {
        matches!(
            self.float_leg.compounding,
            FloatingLegCompounding::CompoundedInArrears { .. }
                | FloatingLegCompounding::CompoundedWithObservationShift { .. }
                | FloatingLegCompounding::CompoundedWithRateCutoff { .. }
        ) && self.float_leg.forward_curve_id == self.fixed_leg.discount_curve_id
    }

    /// Compute PV of fixed leg (helper for value calculation).
    ///
    /// Discounts all future fixed coupon payments using the discount curve,
    /// applying the fixed leg's day count convention and payment schedule.
    ///
    /// # Arguments
    ///
    /// * `disc` - Discount curve for discounting cashflows
    /// * `as_of` - Valuation date (only future cashflows are included)
    ///
    /// # Returns
    ///
    /// Present value of the fixed leg in the swap's notional currency.
    ///
    /// # Numerical Stability
    ///
    /// Uses Kahan compensated summation for accurate PV calculation on
    /// long-dated swaps with many periods (30Y+ = 60+ semi-annual payments).
    /// Discounts the amounts and payment dates emitted by the fixed-leg schedule.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the valuation date discount factor is below
    /// the curve-level positivity check in `df_between_dates`.
    pub(crate) fn pv_fixed_leg(
        &self,
        disc: &dyn Discounting,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        Ok(self.fixed_leg_values(disc, as_of, false)?.0)
    }

    // Read the accrual itself, even when the coupon rate is zero. Dividing
    // the fixed PV by the coupon would lose this information.
    fn fixed_leg_values(
        &self,
        disc: &dyn Discounting,
        as_of: Date,
        need_annuity: bool,
    ) -> Result<(f64, f64)> {
        let sched = crate::irs::cashflow::fixed_leg_schedule(self)?;

        let mut pv = NeumaierAccumulator::new();
        let mut annuity = NeumaierAccumulator::new();
        for flow in sched.get_flows() {
            if flow.get_date() > as_of
                && matches!(
                    flow.get_kind(),
                    finstack_quant_core::cashflow::CFKind::Fixed
                        | finstack_quant_core::cashflow::CFKind::Stub
                )
            {
                let discount = disc.df_between_dates(as_of, flow.get_date())?;
                pv.add(flow.get_amount().amount() * discount)?;
                if need_annuity {
                    annuity.add(flow.get_accrual_factor() * discount)?;
                }
            }
        }
        Ok((pv.get_total()?, annuity.get_total()?))
    }

    /// Compute PV of floating leg (helper for value calculation).
    ///
    /// Projects floating rate coupons, applies any quoted spread, and discounts
    /// to present value. Term-rate legs (LIBOR-style, SOFR 3M) project from the
    /// forward curve; compounded RFR legs compound daily overnight rates from the
    /// forward curve (or, for single-curve OIS without one, the discount curve)
    /// and read past observations from the fixings stored under the index id.
    ///
    /// # Arguments
    ///
    /// * `context` - Market data holding the fixed-leg discount curve, the
    ///   floating-leg forward curve and any historical fixings (`FIXING:<index>`);
    ///   fixings are required when `reset_date < as_of` for any period
    /// * `as_of` - Valuation date (only future cashflows are included)
    ///
    /// # Returns
    ///
    /// Present value of the floating leg in the swap's notional currency.
    ///
    /// # Market Standards (ISDA 2021; ISDA 2006 legacy transactions)
    ///
    /// - Reset dates are computed as `accrual_start - reset_lag_days`, adjusted
    ///   using the fixing calendar if specified (otherwise the payment calendar).
    /// - Forward rates are projected using the forward curve's day count convention
    ///   and base date, ensuring consistency with curve construction.
    /// - Accrual fractions use the floating leg's day count convention (e.g., ACT/360).
    /// - For seasoned swaps with past resets, historical fixings are used instead of
    ///   forward projection.
    ///
    /// # Numerical Stability
    ///
    /// Uses Kahan compensated summation for accurate PV calculation on
    /// long-dated swaps with many periods (30Y+ = 120+ quarterly payments).
    /// Discounts the amounts and payment dates emitted by the floating-leg schedule.
    ///
    /// # Errors
    ///
    /// Returns a validation error if:
    /// - The valuation date discount factor is below the numerical stability threshold
    /// - Historical fixings are required but not provided or missing for a reset date
    pub(crate) fn pv_float_leg(
        &self,
        context: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        // Reuse the floating schedule's exact period projection while omitting
        // the projected-fixing metadata needed only by cashflow exports.
        use finstack_quant_core::cashflow::CFKind;

        if as_of >= self.float_leg.end
            && self
                .last_float_payment_date()?
                .is_none_or(|date| date <= as_of)
        {
            return Ok(0.0);
        }
        let disc = context.get_discounting(self.fixed_leg.discount_curve_id.as_ref())?;
        let float_sched = crate::irs::cashflow::float_leg_schedule_with_curves_as_of(
            self,
            Some(context),
            Some(as_of),
            false,
        )?;

        let mut acc = NeumaierAccumulator::new();
        for flow in float_sched.get_flows() {
            if flow.get_kind() != CFKind::Floating {
                continue;
            }
            let payment_date = flow.get_date();
            if payment_date <= as_of {
                continue;
            }
            let df = disc.as_ref().df_between_dates(as_of, payment_date)?;
            acc.add(flow.get_amount().amount() * df)?;
        }
        acc.get_total()
    }
}

/// Compute the net present value (NPV) of an interest rate swap.
///
/// Calculates the swap's mark-to-market value by computing the present value
/// of both fixed and floating legs, then taking their difference according to
/// the swap's pay/receive direction.
///
/// For OIS swaps (overnight-indexed with compounding), uses the discount-only
/// method. For term-rate swaps, projects floating rates from the forward curve.
///
/// # Arguments
///
/// * `irs` - The interest rate swap to value
/// * `context` - Market context containing discount and forward curves
/// * `as_of` - Valuation date
///
/// # Returns
///
/// Net present value of the swap in the notional currency. Positive values
/// indicate the swap is in-the-money for the holder (based on pay/receive side).
///
/// # Errors
///
/// Returns an error if:
/// - Required curves (discount or forward) are not found in the market context
/// - Discount factor calculations fail due to numerical instability
/// - Date calculations fail
///
/// # Examples
///
/// ```text
/// use finstack_quant_valuations_rates::irs::{InterestRateSwap, pricer};
/// use finstack_quant_core::market_data::context::MarketContext;
/// use finstack_quant_core::dates::Date;
/// # use time::Month;
///
/// # fn example() -> finstack_quant_core::Result<()> {
/// let irs = InterestRateSwap::example()?;
/// // Build market context with required curves
/// let mut context = MarketContext::new();
/// // ... add USD-OIS and USD-SOFR-3M curves ...
///
/// let as_of = Date::from_calendar_date(2024, Month::January, 1)
///     .map_err(|e| finstack_quant_core::Error::Validation(format!("{}", e)))?;
///
/// let npv = pricer::compute_pv(&irs, &context, as_of)?;
/// println!("Swap NPV: {}", npv);
/// # Ok(())
/// # }
/// ```
pub(crate) fn compute_pv(
    irs: &InterestRateSwap,
    context: &MarketContext,
    as_of: Date,
) -> Result<Money> {
    let npv_val = compute_pv_raw(irs, context, as_of)?;
    Money::from_model_value(npv_val, irs.notional.currency())
}

/// Compute the raw Net Present Value (f64) without rounding.
pub(crate) fn compute_pv_raw(
    irs: &InterestRateSwap,
    context: &MarketContext,
    as_of: Date,
) -> Result<f64> {
    Ok(compute_legs(irs, context, as_of, false)?.net(irs.side))
}

fn compute_legs(
    irs: &InterestRateSwap,
    context: &MarketContext,
    as_of: Date,
    need_annuity: bool,
) -> Result<LegValues> {
    if as_of >= irs.fixed_leg.end.max(irs.float_leg.end)
        && irs
            .last_contractual_payment_date()?
            .is_none_or(|date| date <= as_of)
    {
        return Ok(LegValues::default());
    }
    let disc = context.get_discounting(irs.fixed_leg.discount_curve_id.as_ref())?;
    let (fixed, annuity) = irs.fixed_leg_values(disc.as_ref(), as_of, need_annuity)?;
    Ok(LegValues {
        fixed,
        floating: compute_float_leg_pv(irs, context, as_of)?,
        annuity,
    })
}

/// Compute the floating-leg PV.
///
/// Every supported compounding goes through [`InterestRateSwap::pv_float_leg`],
/// which discounts the same signed schedule the cashflow surface emits
/// (term-rate projection for `Simple`, daily compounded RFR projection with
/// fixings for the compounded variants).
///
/// # Arguments
///
/// * `irs` - Swap whose floating leg is valued
/// * `context` - Market data holding the discount/forward curves and fixings
/// * `as_of` - Valuation date; payments on or before it are excluded
///
/// # Errors
///
/// Returns an error for `SimpleAverage` legs (unsupported), when a required
/// curve is missing, or when the leg projection fails.
pub(crate) fn compute_float_leg_pv(
    irs: &InterestRateSwap,
    context: &MarketContext,
    as_of: Date,
) -> Result<f64> {
    if matches!(
        irs.float_leg.compounding,
        FloatingLegCompounding::SimpleAverage
    ) {
        return Err(crate::swap_legs::simple_average_unsupported());
    }
    irs.pv_float_leg(context, as_of)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::irs::cashflow::full_signed_schedule_with_curves;
    use crate::swap_legs::add_payment_delay;
    use finstack_quant_valuations_core::instruments::Instrument;

    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCountContext;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use time::Month;

    #[test]
    fn is_single_curve_ois_classification() {
        // Start from the example vanilla IRS (term-rate style)
        let mut irs = InterestRateSwap::example().expect("Example should construct successfully");
        assert!(
            !irs.is_single_curve_ois(),
            "Vanilla term-rate IRS with Simple compounding must not be OIS"
        );

        // Turn it into an OIS-style swap: use overnight compounding and align
        // the floating index with the fixed-leg discount curve.
        irs.float_leg.compounding =
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };
        irs.float_leg.forward_curve_id = irs.fixed_leg.discount_curve_id.clone();

        assert!(
            irs.is_single_curve_ois(),
            "Swap with overnight compounding and matching index/discount curves \
             should be classified as OIS"
        );
    }

    fn date(y: i32, m: u8, d: u8) -> Date {
        Date::from_calendar_date(y, Month::try_from(m).expect("valid month"), d)
            .expect("valid date")
    }

    #[test]
    fn price_and_leg_metrics_build_each_schedule_once() {
        use crate::irs::cashflow::{FIXED_BUILDS, FLOAT_BUILDS};
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_valuations_core::metrics::MetricId;

        let as_of = date(2023, 12, 20);
        let market = MarketContext::new()
            .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).unwrap())
            .unwrap()
            .insert(ForwardCurve::flat("USD-SOFR-3M", as_of, 0.045, DayCount::Act365F).unwrap())
            .unwrap();
        let mut swap = InterestRateSwap::example().unwrap();
        swap.fixed_leg.payment_lag_days = 2;
        swap.fixed_leg.end = date(2028, 12, 20);
        swap.float_leg.end = date(2028, 11, 20);
        assert!(
            crate::irs::cashflow::fixed_leg_schedule(&swap)
                .unwrap()
                .get_flows()
                .iter()
                .any(|flow| flow.get_kind() == finstack_quant_core::cashflow::CFKind::Stub)
        );
        let metrics = [
            MetricId::ParRate,
            MetricId::Annuity,
            MetricId::PvFloat,
            MetricId::PvFixed,
        ];
        for side in [PayReceive::Pay, PayReceive::Receive] {
            swap.side = side;
            let expected = discount_irs_schedule(&swap, &market, as_of).unwrap();
            FIXED_BUILDS.set(0);
            FLOAT_BUILDS.set(0);
            let result = swap
                .price_with_metrics(&market, as_of, &metrics, Default::default())
                .unwrap();
            assert_eq!((FIXED_BUILDS.get(), FLOAT_BUILDS.get()), (1, 1));
            let fixed = result.measures[&MetricId::PvFixed];
            let floating = result.measures[&MetricId::PvFloat];
            let annuity = result.measures[&MetricId::Annuity];
            assert!(fixed > 0.0 && floating > 0.0 && annuity > 0.0);
            assert!((result.value.amount() - expected).abs() < 1e-7);
            assert!((fixed - swap.notional.amount() * 0.04 * annuity).abs() < 1e-7);
            assert_eq!(
                result.measures[&MetricId::ParRate],
                floating / (swap.notional.amount() * annuity)
            );
        }
    }

    fn discount_irs_schedule(
        swap: &InterestRateSwap,
        ctx: &MarketContext,
        as_of: Date,
    ) -> Result<f64> {
        let disc = ctx.get_discount(swap.fixed_leg.discount_curve_id.as_ref())?;
        let schedule = full_signed_schedule_with_curves(swap, Some(ctx))?;
        schedule.get_flows().iter().try_fold(0.0, |acc, flow| {
            let payment_date = flow.get_date();
            let df = disc.df_between_dates(as_of, payment_date)?;
            Ok(acc + flow.get_amount().amount() * df)
        })
    }

    #[test]
    fn compounded_ois_seasoned_uses_fixings_and_projection() {
        use finstack_quant_core::dates::{BusinessDayConvention, DateExt, DayCount, Tenor};

        // Use August 2024 dates: no NYSE holidays between Aug 1 and Aug 30, so
        // weekday stepping (used by the hand-computed expected value) and NYSE
        // business-day stepping (used by the pricer after M-10 calendar defaulting)
        // produce identical daily schedules and the two valuations agree.
        let as_of = date(2024, 8, 14);
        let start = date(2024, 8, 1);
        let end = date(2024, 8, 30);

        let disc_id = CurveId::new("USD-OIS");
        let fwd_id = CurveId::new("USD-OIS-FWD");
        let disc_rate: f64 = 0.02;
        let df_1y = (-disc_rate).exp();
        let disc = DiscountCurve::builder(disc_id.clone())
            .base_date(as_of)
            .knots(vec![(0.0, 1.0), (1.0, df_1y)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");

        let fwd_rate = 0.03;
        let fwd = ForwardCurve::flat(fwd_id.clone(), as_of, fwd_rate, DayCount::Act360)
            .expect("forward curve");

        let fixing_rate = 0.05;
        let mut obs = Vec::new();
        let mut d = start;
        while d < as_of {
            obs.push((d, fixing_rate));
            d = d.add_weekdays(1).expect("valid date shift");
        }
        let fixings = ScalarTimeSeries::new(
            format!("FIXING:{}", fwd_id.as_str()),
            obs,
            None,
            finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .expect("fixings series");

        let ctx = MarketContext::new()
            .insert(disc.clone())
            .expect("insert market curve")
            .insert(fwd)
            .expect("insert market curve")
            .insert_series(fixings);

        let swap = InterestRateSwap::builder()
            .id(InstrumentId::new("OIS-SEASONED"))
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .side(finstack_quant_valuations_core::instruments::PayReceive::Pay)
            .fixed_leg(crate::FixedLegSpec {
                discount_curve_id: disc_id.clone(),
                rate: rust_decimal::Decimal::ZERO,
                frequency: Tenor::monthly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                start,
                end,

                payment_lag_days: 0,
                end_of_month: false,
            })
            .float_leg(crate::FloatLegSpec {
                discount_curve_id: disc_id,
                index_id: fwd_id.as_str().into(),
                forward_curve_id: fwd_id,
                spread_bp: rust_decimal::Decimal::ZERO,
                frequency: Tenor::monthly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                reset_lag_days: 0,
                fixing_calendar_id: None,
                start,
                end,
                compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
                payment_lag_days: 0,
                end_of_month: false,
            })
            .build()
            .expect("swap");

        let pv = swap.value(&ctx, as_of).expect("seasoned OIS PV");

        let mut acc = 1.0;
        let mut day = start;
        while day < end {
            let next = day.add_weekdays(1).expect("valid date shift");
            let step_end = if next > end { end } else { next };
            let dcf = DayCount::Act360
                .year_fraction(day, step_end, DayCountContext::default())
                .expect("dcf");
            if day < as_of {
                acc *= 1.0 + fixing_rate * dcf;
            } else {
                // ForwardCurve::flat models continuous growth exp(fwd_rate * dcf).
                acc *= (fwd_rate * dcf).exp();
            }
            day = step_end;
        }

        let payment_date = add_payment_delay(end, 0, None).expect("payment delay");
        let df = disc.df_between_dates(as_of, payment_date).expect("df");
        let expected = 1_000_000.0 * (acc - 1.0) * df;

        let diff = (pv.amount() - expected).abs();
        // Allow small tolerance for day count/business day handling differences
        assert!(
            diff < 0.01,
            "Seasoned OIS PV should match fixing/projection compounding, diff={}",
            diff
        );
    }

    #[test]
    fn compounded_ois_with_lookback_uses_discount_only_projection_when_forward_missing() {
        // Single-curve OIS setups often only load the discount curve. We still want
        // lookback/shift to take effect (i.e., not be silently ignored).
        let as_of = date(2024, 1, 1);
        let start = date(2024, 2, 1);
        let end = date(2024, 5, 1);

        let disc_id = CurveId::new("USD-OIS");
        let disc = DiscountCurve::builder(disc_id.clone())
            .base_date(as_of)
            .knots(vec![(0.0, 1.0), (0.25, 0.99), (1.0, 0.95)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");

        let ctx = MarketContext::new()
            .insert(disc)
            .expect("insert market curve");

        let swap_no_lookback = InterestRateSwap::builder()
            .id(InstrumentId::new("OIS-NO-LOOKBACK"))
            .notional(Money::from((10_000_000_i64, Currency::USD)))
            .side(finstack_quant_valuations_core::instruments::PayReceive::Pay)
            .fixed_leg(crate::FixedLegSpec {
                discount_curve_id: disc_id.clone(),
                rate: rust_decimal::Decimal::try_from(0.03).expect("valid"),
                frequency: finstack_quant_core::dates::Tenor::quarterly(),
                day_count: finstack_quant_core::dates::DayCount::Act360,
                business_day_convention:
                    finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                start,
                end,

                payment_lag_days: 0,
                end_of_month: false,
            })
            .float_leg(crate::FloatLegSpec {
                discount_curve_id: disc_id.clone(),
                index_id: disc_id.as_str().into(),
                forward_curve_id: disc_id, // single-curve: same id as discount
                spread_bp: rust_decimal::Decimal::ZERO,
                frequency: finstack_quant_core::dates::Tenor::quarterly(),
                day_count: finstack_quant_core::dates::DayCount::Act360,
                business_day_convention:
                    finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                reset_lag_days: 0,
                start,
                end,
                compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 }, // lookback=0
                fixing_calendar_id: None,
                payment_lag_days: 0,
                end_of_month: false,
            })
            .build()
            .expect("swap");

        let mut swap_lookback = swap_no_lookback.clone();
        swap_lookback.id = InstrumentId::new("OIS-LOOKBACK-2D");
        // Cleared-OIS presets (sofr/sonia/...) are plain in-arrears with no
        // lookback; use an explicit FRN-style 2-day lookback to exercise the
        // lookback path without a forward curve.
        swap_lookback.float_leg.compounding =
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 2 };

        // Both should price without a forward curve present.
        let pv0 = swap_no_lookback.value(&ctx, as_of).expect("pv no lookback");
        let pv2 = swap_lookback.value(&ctx, as_of).expect("pv lookback");

        // The lookback should have a non-zero effect under a non-flat curve.
        assert!(
            (pv0.amount() - pv2.amount()).abs() > 1e-8,
            "Expected PV to differ with lookback; pv0={}, pv2={}",
            pv0.amount(),
            pv2.amount()
        );
    }

    /// Tests that compounded OIS pricing fails when fixing_calendar_id is specified but not
    /// found in the calendar_by_id.
    ///
    /// This validates the fix for the silent fallback to weekday stepping issue identified
    /// in the quant code review. For RFR compounding (SOFR, ESTR), incorrect calendar
    /// handling produces material accrual errors.
    #[test]
    fn compounded_ois_fails_when_calendar_missing() {
        let as_of = date(2024, 1, 1);
        let start = date(2024, 2, 1);
        let end = date(2024, 5, 1);

        let disc_id = CurveId::new("USD-OIS");
        let disc = DiscountCurve::builder(disc_id.clone())
            .base_date(as_of)
            .knots(vec![(0.0, 1.0), (0.25, 0.99), (1.0, 0.95)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");

        let ctx = MarketContext::new()
            .insert(disc)
            .expect("insert market curve");

        // Create swap with an explicitly specified but non-existent fixing calendar
        let swap = InterestRateSwap::builder()
            .id(InstrumentId::new("OIS-MISSING-CAL"))
            .notional(Money::from((10_000_000_i64, Currency::USD)))
            .side(finstack_quant_valuations_core::instruments::PayReceive::Pay)
            .fixed_leg(crate::FixedLegSpec {
                discount_curve_id: disc_id.clone(),
                rate: rust_decimal::Decimal::try_from(0.03).expect("valid"),
                frequency: finstack_quant_core::dates::Tenor::quarterly(),
                day_count: finstack_quant_core::dates::DayCount::Act360,
                business_day_convention:
                    finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                start,
                end,

                payment_lag_days: 0,
                end_of_month: false,
            })
            .float_leg(crate::FloatLegSpec {
                discount_curve_id: disc_id.clone(),
                index_id: disc_id.as_str().into(),
                forward_curve_id: disc_id,
                spread_bp: rust_decimal::Decimal::ZERO,
                frequency: finstack_quant_core::dates::Tenor::quarterly(),
                day_count: finstack_quant_core::dates::DayCount::Act360,
                business_day_convention:
                    finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                reset_lag_days: 0,
                start,
                end,
                compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
                // This calendar ID does not exist in the registry
                fixing_calendar_id: Some("NONEXISTENT-CALENDAR-XYZ".into()),
                payment_lag_days: 0,
                end_of_month: false,
            })
            .build()
            .expect("swap");

        // Pricing should fail with a validation error about the missing calendar
        let result = swap.value(&ctx, as_of);
        assert!(
            result.is_err(),
            "Expected pricing to fail when fixing_calendar_id is specified but not found"
        );

        let err = result.expect_err("Expected pricing to fail");
        let err_msg = err.to_string();
        assert!(
            err_msg.contains("NONEXISTENT-CALENDAR-XYZ") || err_msg.contains("calendar"),
            "Error message should mention the missing calendar ID, got: {}",
            err_msg
        );
    }

    /// Tests that compounded OIS pricing succeeds with convention defaults when no
    /// fixing calendar is specified.
    ///
    /// When fixing_calendar_id is None, we fall back to the rate index conventions
    /// (calendar + payment lag) instead of weekday-only stepping.
    #[test]
    fn compounded_ois_succeeds_with_weekday_stepping_when_no_calendar() {
        let as_of = date(2024, 1, 1);
        let start = date(2024, 2, 1);
        let end = date(2024, 5, 1);

        let disc_id = CurveId::new("USD-OIS");
        let disc = DiscountCurve::builder(disc_id.clone())
            .base_date(as_of)
            .knots(vec![(0.0, 1.0), (0.25, 0.99), (1.0, 0.95)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");

        let ctx = MarketContext::new()
            .insert(disc)
            .expect("insert market curve");

        // Create swap with NO fixing_calendar_id (defaults should be applied)
        let swap = InterestRateSwap::builder()
            .id(InstrumentId::new("OIS-NO-CALENDAR"))
            .notional(Money::from((10_000_000_i64, Currency::USD)))
            .side(finstack_quant_valuations_core::instruments::PayReceive::Pay)
            .fixed_leg(crate::FixedLegSpec {
                discount_curve_id: disc_id.clone(),
                rate: rust_decimal::Decimal::try_from(0.03).expect("valid"),
                frequency: finstack_quant_core::dates::Tenor::quarterly(),
                day_count: finstack_quant_core::dates::DayCount::Act360,
                business_day_convention:
                    finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                start,
                end,

                payment_lag_days: 0,
                end_of_month: false,
            })
            .float_leg(crate::FloatLegSpec {
                discount_curve_id: disc_id.clone(),
                index_id: disc_id.as_str().into(),
                forward_curve_id: disc_id,
                spread_bp: rust_decimal::Decimal::ZERO,
                frequency: finstack_quant_core::dates::Tenor::quarterly(),
                day_count: finstack_quant_core::dates::DayCount::Act360,
                business_day_convention:
                    finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                reset_lag_days: 0,
                start,
                end,
                compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
                // No fixing_calendar_id - intentional weekday stepping
                fixing_calendar_id: None,
                payment_lag_days: 0,
                end_of_month: false,
            })
            .build()
            .expect("swap");

        let resolved = swap.resolved_float_leg().expect("resolved float leg");
        // calendar_id: None stays None (no longer overridden by convention).
        // Users wanting convention calendars should set them explicitly.
        assert_eq!(resolved.calendar_id.as_deref(), None);
        assert_eq!(resolved.fixing_calendar_id.as_deref(), None);
        // payment_lag_days: 0 is explicitly set and stays 0 (not overridden by convention).
        // Use negative value (e.g., -1) to request convention default.
        assert_eq!(resolved.payment_lag_days, 0);

        // Pricing should succeed when defaults are applied
        let result = swap.value(&ctx, as_of);
        assert!(
            result.is_ok(),
            "Expected pricing to succeed with convention defaults, got: {:?}",
            result.err()
        );

        // Verify we get a reasonable PV (non-zero, finite)
        let pv = result.expect("Pricing should succeed");
        assert!(
            pv.amount().is_finite(),
            "PV should be finite, got: {}",
            pv.amount()
        );
    }

    #[test]
    fn compounded_ois_value_raw_matches_leg_pricer_without_forward_curve() {
        use finstack_quant_core::dates::{BusinessDayConvention, DayCount, Tenor};

        let as_of = date(2024, 1, 1);
        let start = date(2024, 2, 1);
        let end = date(2024, 5, 1);

        let disc_id = CurveId::new("USD-OIS");
        let disc = DiscountCurve::builder(disc_id.clone())
            .base_date(as_of)
            .knots(vec![(0.0, 1.0), (0.25, 0.99), (1.0, 0.95)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");
        let ctx = MarketContext::new()
            .insert(disc.clone())
            .expect("insert market curve");

        let swap = InterestRateSwap::builder()
            .id(InstrumentId::new("OIS-VALUE-RAW-NO-FWD"))
            .notional(Money::from((10_000_000_i64, Currency::USD)))
            .side(finstack_quant_valuations_core::instruments::PayReceive::Pay)
            .fixed_leg(crate::FixedLegSpec {
                discount_curve_id: disc_id.clone(),
                rate: rust_decimal::Decimal::try_from(0.03).expect("valid"),
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                start,
                end,

                payment_lag_days: 0,
                end_of_month: false,
            })
            .float_leg(crate::FloatLegSpec {
                discount_curve_id: disc_id.clone(),
                index_id: disc_id.as_str().into(),
                forward_curve_id: disc_id,
                spread_bp: rust_decimal::Decimal::ZERO,
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                reset_lag_days: 0,
                fixing_calendar_id: None,
                start,
                end,
                compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
                payment_lag_days: 0,
                end_of_month: false,
            })
            .build()
            .expect("swap");

        let pv_fixed = swap.pv_fixed_leg(&disc, as_of).expect("fixed leg");
        let pv_float = swap
            .pv_float_leg(&ctx, as_of)
            .expect("compounded float leg");
        let expected = pv_float - pv_fixed;

        let actual = compute_pv_raw(&swap, &ctx, as_of).expect("value_raw should succeed");
        let diff = (actual - expected).abs();
        assert!(
            diff < 1e-8,
            "value_raw should use compounded OIS leg pricing, diff={diff}"
        );
    }

    #[test]
    fn compounded_ois_schedule_matches_leg_pricer_without_forward_curve() {
        use finstack_quant_core::dates::{BusinessDayConvention, DayCount, Tenor};

        let as_of = date(2024, 1, 1);
        let start = date(2024, 2, 1);
        let end = date(2024, 5, 1);

        let disc_id = CurveId::new("USD-OIS");
        let disc = DiscountCurve::builder(disc_id.clone())
            .base_date(as_of)
            .knots(vec![(0.0, 1.0), (0.25, 0.99), (1.0, 0.95)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");
        let ctx = MarketContext::new()
            .insert(disc)
            .expect("insert market curve");

        let swap = InterestRateSwap::builder()
            .id(InstrumentId::new("OIS-SCHEDULE-NO-FWD"))
            .notional(Money::from((10_000_000_i64, Currency::USD)))
            .side(finstack_quant_valuations_core::instruments::PayReceive::Pay)
            .fixed_leg(crate::FixedLegSpec {
                discount_curve_id: disc_id.clone(),
                rate: rust_decimal::Decimal::try_from(0.03).expect("valid"),
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                start,
                end,

                payment_lag_days: 0,
                end_of_month: false,
            })
            .float_leg(crate::FloatLegSpec {
                discount_curve_id: disc_id.clone(),
                index_id: disc_id.as_str().into(),
                forward_curve_id: disc_id,
                spread_bp: rust_decimal::Decimal::ZERO,
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                reset_lag_days: 0,
                fixing_calendar_id: None,
                start,
                end,
                compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
                payment_lag_days: 0,
                end_of_month: false,
            })
            .build()
            .expect("swap");

        let expected = compute_pv_raw(&swap, &ctx, as_of).expect("leg-pricer pv");
        let actual = discount_irs_schedule(&swap, &ctx, as_of).expect("schedule pv");
        let diff = (actual - expected).abs();
        assert!(
            diff < 1e-8,
            "canonical IRS schedule should support single-curve compounded OIS, diff={diff}"
        );
        let mut lagged = swap;
        lagged.fixed_leg.payment_lag_days = 3;
        lagged.float_leg.payment_lag_days = 3;
        let lagged_pv = compute_pv_raw(&lagged, &ctx, as_of).expect("lagged leg-pricer pv");
        let schedule_pv = discount_irs_schedule(&lagged, &ctx, as_of).expect("lagged schedule pv");
        assert!(
            (lagged_pv - schedule_pv).abs() < 1e-8,
            "payment lag must be applied once and fixed coupons must retain contractual accrual"
        );
    }

    #[test]
    fn compounded_ois_schedule_matches_seasoned_fixings_and_projection() {
        use finstack_quant_core::dates::{BusinessDayConvention, DateExt, DayCount, Tenor};

        let as_of = date(2024, 8, 14);
        let start = date(2024, 8, 1);
        let end = date(2024, 8, 30);

        let disc_id = CurveId::new("USD-OIS");
        let fwd_id = CurveId::new("USD-OIS-FWD");
        let disc_rate: f64 = 0.02;
        let df_1y = (-disc_rate).exp();
        let disc = DiscountCurve::builder(disc_id.clone())
            .base_date(as_of)
            .knots(vec![(0.0, 1.0), (1.0, df_1y)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");

        let fwd_rate = 0.03;
        let fwd = ForwardCurve::flat(fwd_id.clone(), as_of, fwd_rate, DayCount::Act360)
            .expect("forward curve");

        let fixing_rate = 0.05;
        let mut obs = Vec::new();
        let mut d = start;
        while d < as_of {
            obs.push((d, fixing_rate));
            d = d.add_weekdays(1).expect("valid date shift");
        }
        let fixings = ScalarTimeSeries::new(
            format!("FIXING:{}", fwd_id.as_str()),
            obs,
            None,
            finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .expect("fixings series");

        let ctx = MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
            .insert(fwd)
            .expect("insert market curve")
            .insert_series(fixings);

        let swap = InterestRateSwap::builder()
            .id(InstrumentId::new("OIS-SCHEDULE-SEASONED"))
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .side(finstack_quant_valuations_core::instruments::PayReceive::Pay)
            .fixed_leg(crate::FixedLegSpec {
                discount_curve_id: disc_id.clone(),
                rate: rust_decimal::Decimal::ZERO,
                frequency: Tenor::monthly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                start,
                end,

                payment_lag_days: 0,
                end_of_month: false,
            })
            .float_leg(crate::FloatLegSpec {
                discount_curve_id: disc_id,
                index_id: fwd_id.as_str().into(),
                forward_curve_id: fwd_id,
                spread_bp: rust_decimal::Decimal::ZERO,
                frequency: Tenor::monthly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                reset_lag_days: 0,
                fixing_calendar_id: None,
                start,
                end,
                compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
                payment_lag_days: 0,
                end_of_month: false,
            })
            .build()
            .expect("swap");

        let expected = compute_pv_raw(&swap, &ctx, as_of).expect("leg-pricer pv");
        let actual = discount_irs_schedule(&swap, &ctx, as_of).expect("schedule pv");
        let diff = (actual - expected).abs();
        assert!(
            diff < 1e-8,
            "canonical IRS schedule should preserve seasoned compounded OIS economics, diff={diff}"
        );
    }

    /// Test OIS floating leg PV matches analytical identity: PV_float = N × (DF(start) - DF(end))
    ///
    /// For single-curve OIS with no lookback, no observation shift, and no spread,
    /// the compounded floating leg PV should exactly equal the discount factor identity.
    /// This is a fundamental property of OIS pricing that must hold.
    ///
    /// # References
    ///
    /// - Hull, J.C. "Options, Futures, and Other Derivatives", Chapter 7 `docs/REFERENCES.md#hull-options-futures`
    /// - The identity follows from: ∏(1 + r_i × dcf_i) = DF(start)/DF(end)
    ///   when r_i is derived from the discount curve.
    #[test]
    fn ois_floating_leg_matches_analytical_identity() {
        use finstack_quant_core::dates::{BusinessDayConvention, DayCount, Tenor};

        let as_of = date(2024, 1, 2); // Tuesday
        // Use dates that don't require business day adjustment (both weekdays)
        let start = date(2024, 3, 4); // Monday
        let end = date(2024, 6, 3); // Monday

        // Create a non-flat curve to make the test meaningful
        let disc_id = CurveId::new("USD-OIS");
        let disc = DiscountCurve::builder(disc_id.clone())
            .base_date(as_of)
            .knots(vec![
                (0.0, 1.0),
                (0.25, 0.9925), // ~3% rate
                (0.5, 0.9850),  // ~3% rate
                (1.0, 0.9650),  // ~3.5% rate
            ])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");

        let ctx = MarketContext::new()
            .insert(disc.clone())
            .expect("insert market curve");

        // Create an OIS swap with NO lookback, NO observation shift, NO spread.
        // These are the conditions under which the identity is exact.
        let swap = InterestRateSwap::builder()
            .id(InstrumentId::new("OIS-IDENTITY-TEST"))
            .notional(Money::from((10_000_000_i64, Currency::USD)))
            .side(finstack_quant_valuations_core::instruments::PayReceive::Pay)
            .fixed_leg(crate::FixedLegSpec {
                discount_curve_id: disc_id.clone(),
                rate: rust_decimal::Decimal::ZERO, // Zero fixed rate for this test
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                start,
                end,

                payment_lag_days: 0, // No payment delay for exact identity
                end_of_month: false,
            })
            .float_leg(crate::FloatLegSpec {
                discount_curve_id: disc_id.clone(),
                index_id: disc_id.as_str().into(),
                forward_curve_id: disc_id, // Single-curve: forward = discount
                spread_bp: rust_decimal::Decimal::ZERO, // No spread
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: None,
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                reset_lag_days: 0,
                start,
                end,
                compounding: FloatingLegCompounding::CompoundedInArrears {
                    lookback_days: 0, // No lookback // No observation shift
                },
                fixing_calendar_id: None,
                payment_lag_days: 0, // No payment delay
                end_of_month: false,
            })
            .build()
            .expect("swap");

        // Calculate floating leg PV using the pricer
        let pv_float = swap.pv_float_leg(&ctx, as_of).expect("float leg PV");

        // Calculate analytical identity: N × (DF(start) - DF(end))
        // Note: This is the PV of receiving the floating leg payments
        let df_start = disc.df_between_dates(as_of, start).expect("df_start");
        let df_end = disc.df_between_dates(as_of, end).expect("df_end");
        let expected_pv = swap.notional.amount() * (df_start - df_end);

        // The identity should hold to high precision (< 1 currency unit on 10MM)
        let error = (pv_float - expected_pv).abs();
        assert!(
            error < 1.0,
            "OIS floating leg identity violated!\n\
             Computed PV:  {:.6}\n\
             Expected PV:  {:.6}\n\
             Error:        {:.6}\n\
             DF(start):    {:.6}\n\
             DF(end):      {:.6}",
            pv_float,
            expected_pv,
            error,
            df_start,
            df_end
        );

        // Additional check: error should be < 0.01% of notional
        let relative_error = error / swap.notional.amount();
        assert!(
            relative_error < 1e-6,
            "OIS identity relative error too large: {:.2e}",
            relative_error
        );
    }
}
