use crate::bond::Bond;
use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DayCount, DayCountContext, HolidayCalendar, Schedule, StubKind,
    Tenor,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{
    DiscountCurve, ForwardCurve, RateCalibrationPillar, RateCalibrationQuote,
};
use finstack_quant_core::math::growth;
use finstack_quant_valuations_core::market::conventions::{ConventionRegistry, RateIndexKind};

/// Fixed-leg annuity for a bond-style schedule using discount-curve discount factors.
///
/// This computes the standard swap-style annuity:
/// ```text
/// Annuity = Σ (α_i · P(as_of, T_i))
/// ```
/// where `α_i` is the year fraction between consecutive schedule dates under `day_count`,
/// and `P(as_of, T_i)` is the discount factor from `as_of` to date `T_i`.
///
/// The `schedule` is expected to start at the valuation date (`as_of`) and
/// contain strictly increasing dates.
///
/// # Arguments
///
/// * `disc` - Discount curve supplying date-based fixed-leg discount factors.
/// * `day_count` - Fixed-leg accrual day-count convention.
/// * `frequency` - Optional coupon frequency required by conventions such as
///   ACT/ACT (ICMA) and ACT/365L; `None` is valid for conventions without it.
/// * `schedule` - Ordered coupon boundary/payment dates; adjacent pairs form
///   accrual periods and the first date anchors the leg. For ACT/365L, every
///   adjacent pair must be a full contractual coupon; rate or balance
///   subintervals cannot replace its original boundaries.
/// * `icma_grid` - Explicit contractual [`IcmaGrid`](finstack_quant_cashflows::builder::IcmaGrid)
///   required for [`DayCount::ActActIsma`]; never inferred from payment dates.
///
/// # Returns
///
/// The fixed-leg annuity value.
///
/// # Errors
///
/// Returns an error if any year_fraction calculation fails (e.g., invalid dates)
/// or if ACT/ACT (ICMA) is requested without an explicit `icma_grid`.
pub fn fixed_leg_annuity(
    disc: &DiscountCurve,
    day_count: finstack_quant_core::dates::DayCount,
    frequency: Option<finstack_quant_core::dates::Tenor>,
    schedule: &[Date],
    icma_grid: Option<finstack_quant_cashflows::builder::IcmaGrid>,
) -> finstack_quant_core::Result<f64> {
    if schedule.len() < 2 {
        return Ok(0.0);
    }

    if day_count == DayCount::ActActIsma && icma_grid.is_none() {
        return Err(finstack_quant_core::Error::Validation(
            "ACT/ACT (ICMA) annuity requires an explicit contractual IcmaGrid; date inference is disallowed"
                .into(),
        ));
    }
    let mut ann = 0.0;
    let mut prev = schedule[0];
    for &d in &schedule[1..] {
        let alpha = if day_count == finstack_quant_core::dates::DayCount::Act365L {
            day_count.year_fraction(
                prev,
                d,
                DayCountContext {
                    frequency,
                    coupon_period: Some((prev, d)),
                    ..DayCountContext::default()
                },
            )?
        } else {
            finstack_quant_cashflows::builder::icma_year_fraction(
                day_count, frequency, icma_grid, prev, d,
            )?
        };
        let p = disc.df_on_date(d)?;
        ann += alpha * p;
        prev = d;
    }
    Ok(ann)
}

/// Par swap rate from discount-curve discount ratios and a fixed-leg annuity.
///
/// Uses the standard discount-ratio formula:
/// ```text
/// par_rate = (P(as_of, T₀) - P(as_of, Tₙ)) / Annuity
/// ```
/// where the denominator is the fixed-leg annuity computed with `day_count`.
///
/// Returns both the par rate and the annuity so callers can reuse the latter
/// in asset-swap formulas and related analytics.
///
/// # Arguments
///
/// * `disc` - Discount curve supplying date-based fixed-leg discount factors.
/// * `day_count` - Fixed-leg accrual day-count convention.
/// * `frequency` - Optional coupon frequency required by conventions such as
///   ACT/ACT (ICMA) and ACT/365L; `None` is valid for conventions without it.
/// * `schedule` - Ordered coupon boundary/payment dates; the first and last
///   dates define the discount-ratio numerator.
/// * `icma_grid` - Explicit contractual [`IcmaGrid`](finstack_quant_cashflows::builder::IcmaGrid)
///   required for [`DayCount::ActActIsma`].
///
/// # Returns
///
/// Tuple of `(par_rate, annuity)` where:
/// - `par_rate` is the par swap rate (decimal, e.g., 0.05 for 5%)
/// - `annuity` is the fixed-leg annuity value
///
/// # Errors
///
/// Returns an error if the annuity calculation fails (invalid dates/day-count).
pub fn par_rate_and_annuity_from_discount(
    disc: &DiscountCurve,
    day_count: finstack_quant_core::dates::DayCount,
    frequency: Option<finstack_quant_core::dates::Tenor>,
    schedule: &[Date],
    icma_grid: Option<finstack_quant_cashflows::builder::IcmaGrid>,
) -> finstack_quant_core::Result<(f64, f64)> {
    if schedule.len() < 2 {
        return Ok((0.0, 0.0));
    }

    let ann = fixed_leg_annuity(disc, day_count, frequency, schedule, icma_grid)?;
    // Use epsilon check to avoid division by near-zero values that could amplify numerical noise
    if ann.abs() < 1e-12 {
        return Ok((0.0, 0.0));
    }

    let p0 = disc.df_on_date(schedule[0])?;
    // `schedule.len() >= 2` by the guard above, so `schedule[0]` and `schedule[last]` are safe.
    let pn_date = schedule[schedule.len() - 1];
    let pn = disc.df_on_date(pn_date)?;
    let num = p0 - pn;
    Ok((num / ann, ann))
}

pub(crate) fn asw_index_conventions(
    bond: &Bond,
) -> finstack_quant_core::Result<(&finstack_quant_core::types::IndexId, DayCount, Tenor)> {
    if let Some(id) = &bond.instrument_pricing_overrides.model_config.asw_index_id {
        let conventions = ConventionRegistry::try_global()?.require_rate_index(id)?;
        return Ok((
            id,
            conventions.day_count,
            conventions.default_payment_frequency,
        ));
    }
    let coupon = bond.cashflow_spec.floating_coupon_spec().ok_or_else(|| {
        finstack_quant_core::Error::Validation(
            "asset-swap projection requires a contractual asw_index_id".into(),
        )
    })?;
    Ok((
        &coupon.rate_spec.index_id,
        coupon.schedule.get_day_count(),
        coupon.schedule.get_frequency(),
    ))
}

/// Asset-swap forward leg PV and fixed/floating annuities per unit notional.
///
/// # Arguments
///
/// * `disc` - Discount curve supplying present-value factors for both legs.
/// * `fwd` - Forward curve supplying date-based floating reference rates.
/// * `float_day_count` - Contractual floating coupon and spread-annuity accrual basis.
/// * `fixed_day_count` - Fixed-leg accrual day-count convention.
/// * `fixed_frequency` - Optional fixed coupon frequency required by
///   ACT/ACT-style and ACT/365L accrual calculations.
/// * `schedule` - Ordered swap coupon boundary/payment dates shared by both
///   legs.
/// * `float_spread_bp` - Contractual floating-leg spread in basis points,
///   added to every projected forward.
pub fn asset_swap_forward_components(
    disc: &DiscountCurve,
    fwd: &ForwardCurve,
    float_day_count: DayCount,
    fixed_day_count: finstack_quant_core::dates::DayCount,
    fixed_frequency: Option<finstack_quant_core::dates::Tenor>,
    schedule: &[Date],
    float_spread_bp: f64,
) -> finstack_quant_core::Result<(f64, f64, f64)> {
    let fixed_ann = fixed_leg_annuity(disc, fixed_day_count, fixed_frequency, schedule, None)?;

    let (float_pv, float_ann) =
        floating_leg_pv_and_annuity(disc, fwd, float_day_count, schedule, float_spread_bp, None)?;
    Ok((float_pv, fixed_ann, float_ann))
}

/// PV and annuity of an asset-swap floating leg per unit notional.
///
/// Each period `[prev, d]` pays `(forward + spread) · α · P(d)` with `α` under
/// `day_count`; the annuity is `Σ α · P(d)`. Both sums use compensated
/// (Neumaier) summation.
///
/// # Arguments
///
/// * `disc` - Discount curve supplying `P(d)` at each period end.
/// * `fwd` - Forward curve projecting unstarted coupons (see
///   [`asset_swap_projection_rate`]).
/// * `day_count` - Floating-leg accrual day count.
/// * `schedule` - Ordered period boundary dates; fewer than two dates give
///   `(0, 0)`.
/// * `float_spread_bp` - Spread over the index in basis points.
/// * `seasoned` - `Some((market, as_of, index))` fixes periods that started before
///   `as_of` from the contractual index fixing series in `market`;
///   `None` projects every period.
///
/// # Errors
///
/// Returns an error when a year fraction, discount factor or projection
/// fails, or when a started period has no fixing on its reset date.
pub(crate) fn floating_leg_pv_and_annuity(
    disc: &DiscountCurve,
    fwd: &ForwardCurve,
    day_count: finstack_quant_core::dates::DayCount,
    schedule: &[Date],
    float_spread_bp: f64,
    seasoned: Option<(&MarketContext, Date, &finstack_quant_core::types::IndexId)>,
) -> finstack_quant_core::Result<(f64, f64)> {
    if schedule.len() < 2 {
        return Ok((0.0, 0.0));
    }
    let spread = float_spread_bp * 1e-4;
    let mut float_pv = finstack_quant_core::math::summation::NeumaierAccumulator::new();
    let mut float_ann = finstack_quant_core::math::summation::NeumaierAccumulator::new();
    let mut prev = schedule[0];
    for &d in &schedule[1..] {
        let yf = day_count.year_fraction(prev, d, DayCountContext::default())?;
        let df = disc.df_on_date(d)?;
        let forward = match seasoned {
            Some((market, as_of, index)) if prev < as_of => {
                let fixing_id =
                    finstack_quant_core::market_data::fixings::fixing_series_id(index.as_str());
                let fixings = market.get_series(&fixing_id).map_err(|_| {
                    finstack_quant_core::Error::Validation(format!(
                        "Seasoned asset swap requires historical fixing series '{}' for reset date {}; \
                         started term coupons must use observed fixings, not projection",
                        fixing_id, prev
                    ))
                })?;
                fixings.get_value_exact(prev)?
            }
            _ => asset_swap_projection_rate(fwd, prev, d, yf)?,
        };
        float_pv.add((forward + spread) * yf * df)?;
        float_ann.add(yf * df)?;
        prev = d;
    }
    Ok((float_pv.get_total()?, float_ann.get_total()?))
}

/// Project an asset-swap floating coupon from positive projection factors.
fn asset_swap_projection_rate(
    fwd: &ForwardCurve,
    start: Date,
    end: Date,
    accrual_year_fraction: f64,
) -> finstack_quant_core::Result<f64> {
    if end <= start
        || start < fwd.base_date()
        || !accrual_year_fraction.is_finite()
        || accrual_year_fraction <= 0.0
    {
        return Err(finstack_quant_core::Error::Validation(
            "asset-swap projection requires a future positive accrual period".into(),
        ));
    }
    fwd.rate_between_dates(start, end, accrual_year_fraction)
}

/// Sovereign government par yield from `quote_date` to `horizon` computed
/// directly on the named government discount curve `gov_disc` without reading
/// swap calibration quotes (VALUATIONS-BONDS-12 §5).
pub(crate) fn government_par_rate(
    bond: &Bond,
    gov_disc: &DiscountCurve,
    quote_date: Date,
    horizon: Date,
) -> finstack_quant_core::Result<f64> {
    let (day_count, frequency) = match &bond.cashflow_spec {
        crate::bond::CashflowSpec::Fixed(spec) => {
            (spec.schedule.get_day_count(), spec.schedule.get_frequency())
        }
        crate::bond::CashflowSpec::Custom(spec) => spec
            .conventions
            .as_ref()
            .map(|c| (c.get_day_count(), c.get_frequency()))
            .unwrap_or((DayCount::ActAct, Tenor::annual())),
        crate::bond::CashflowSpec::Amortizing { base, .. } => match base.as_ref() {
            crate::bond::CashflowSpec::Fixed(spec) => {
                (spec.schedule.get_day_count(), spec.schedule.get_frequency())
            }
            _ => (DayCount::ActAct, Tenor::annual()),
        },
        _ => (DayCount::ActAct, Tenor::annual()),
    };
    let dates: Vec<Date> = finstack_quant_core::dates::Schedule::builder(quote_date, horizon)?
        .frequency(frequency)
        .stub_rule(StubKind::ShortFront)
        .grid(finstack_quant_core::dates::GridMode::Natural)
        .unadjusted()
        .build()?
        .into_iter()
        .collect();
    let icma_grid = if day_count == DayCount::ActActIsma && dates.len() >= 2 {
        let coupon_period = finstack_quant_cashflows::builder::icma_coupon_period(
            dates[0],
            dates[1],
            frequency,
            StubKind::ShortFront,
            finstack_quant_core::dates::GridMode::Natural,
            horizon,
        )?;
        Some(finstack_quant_cashflows::builder::IcmaGrid {
            coupon_period,
            anchor: horizon,
        })
    } else {
        None
    };
    let (par_rate, annuity) =
        crate::bond::pricing::quote_conversions::par_rate_and_annuity_from_discount(
            gov_disc,
            day_count,
            Some(frequency),
            &dates,
            icma_grid,
        )?;
    if annuity.abs() < 1e-12 {
        return Err(finstack_quant_core::Error::Validation(
            "Government par-rate calculation is undefined for near-zero fixed-leg annuity"
                .to_string(),
        ));
    }
    Ok(par_rate)
}

/// Whether the bond/market supplies a qualified I-spread swap benchmark
/// (either an explicit `asw_forward_curve_id` or at least two calibrated swap
/// quotes on the bond's discount curve).
pub(crate) fn has_i_spread_benchmark(bond: &Bond, market: &MarketContext) -> bool {
    if bond
        .instrument_pricing_overrides
        .model_config
        .asw_forward_curve_id
        .is_some()
    {
        return true;
    }
    market
        .get_discount(bond.discount_curve_id.as_str())
        .is_ok_and(|disc| {
            disc.rate_calibration().is_some_and(|cal| {
                cal.quotes
                    .iter()
                    .filter(|q| matches!(q, RateCalibrationQuote::Swap { .. }))
                    .count()
                    >= 2
            })
        })
}

/// Qualified swap par rate from `quote_date` to `horizon` used as the I-spread
/// benchmark, expressed on the bond's yield compounding frequency
/// (VALUATIONS-BONDS-12 §5).
///
/// Uses:
/// 1. Multi-curve projected floating PV / fixed annuity when the bond supplies
///    an explicit `asw_forward_curve_id` forward projection curve; or
/// 2. Bounded linear interpolation of the curve's swap calibration quotes (with
///    no flat end-tenor clamping).
///
/// Rejects single-curve discount-factor telescoping when neither is present.
pub(crate) fn swap_par_rate(
    bond: &Bond,
    market: &MarketContext,
    disc: &DiscountCurve,
    quote_date: Date,
    horizon: Date,
) -> finstack_quant_core::Result<f64> {
    if horizon <= quote_date {
        return Err(finstack_quant_core::Error::Validation(format!(
            "I-spread swap benchmark requires horizon ({horizon}) strictly after quote_date ({quote_date})"
        )));
    }
    let (day_count, frequency) = match &bond.cashflow_spec {
        crate::bond::CashflowSpec::Fixed(spec) => {
            (spec.schedule.get_day_count(), spec.schedule.get_frequency())
        }
        crate::bond::CashflowSpec::Custom(spec) => spec
            .conventions
            .as_ref()
            .map(|c| (c.get_day_count(), c.get_frequency()))
            .unwrap_or((DayCount::ActAct, Tenor::annual())),
        crate::bond::CashflowSpec::Amortizing { base, .. } => match base.as_ref() {
            crate::bond::CashflowSpec::Fixed(spec) => {
                (spec.schedule.get_day_count(), spec.schedule.get_frequency())
            }
            _ => (DayCount::ActAct, Tenor::annual()),
        },
        _ => (DayCount::ActAct, Tenor::annual()),
    };

    // 1. Bounded swap calibration quote interpolation when calibrated swap quotes exist.
    if let Some(par_swap_rate) = interpolated_swap_quote_rate(disc, quote_date, horizon, frequency)?
    {
        return Ok(par_swap_rate);
    }

    // 2. Multi-curve projected floating PV / fixed annuity when an explicit
    //    forward projection curve is configured on the bond.
    let Some(fwd_id) = bond
        .instrument_pricing_overrides
        .model_config
        .asw_forward_curve_id
        .as_ref()
    else {
        return Err(finstack_quant_core::Error::Validation(format!(
            "I-spread for bond '{}' requires either bounded swap calibration quotes on '{}' \
             or an explicit forward projection curve via instrument_pricing_overrides.model_config.asw_forward_curve_id; \
             single-curve discount-factor swap proxy is disabled",
            bond.id.as_str(),
            disc.id().as_str()
        )));
    };
    let fwd = market.get_forward(fwd_id)?;
    let df_start = disc.df_on_date(quote_date)?;
    if !df_start.is_finite() || df_start <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "I-spread swap discount factor at quote_date must be finite and positive".into(),
        ));
    }

    // Fixed leg on the bond's yield compounding cadence.
    let fixed_dates: Vec<Date> =
        finstack_quant_core::dates::Schedule::builder(quote_date, horizon)?
            .frequency(frequency)
            .stub_rule(StubKind::ShortFront)
            .grid(finstack_quant_core::dates::GridMode::Natural)
            .unadjusted()
            .build()?
            .into_iter()
            .collect();
    let icma_grid = if day_count == DayCount::ActActIsma && fixed_dates.len() >= 2 {
        let coupon_period = finstack_quant_cashflows::builder::icma_coupon_period(
            fixed_dates[0],
            fixed_dates[1],
            frequency,
            StubKind::ShortFront,
            finstack_quant_core::dates::GridMode::Natural,
            horizon,
        )?;
        Some(finstack_quant_cashflows::builder::IcmaGrid {
            coupon_period,
            anchor: horizon,
        })
    } else {
        None
    };
    let (_, fixed_annuity) =
        crate::bond::pricing::quote_conversions::par_rate_and_annuity_from_discount(
            disc,
            day_count,
            Some(frequency),
            &fixed_dates,
            icma_grid,
        )?;
    if !fixed_annuity.is_finite() || fixed_annuity.abs() < 1e-12 {
        return Err(finstack_quant_core::Error::Validation(
            "I-spread multi-curve swap fixed-leg annuity must be finite and non-zero".into(),
        ));
    }

    // Floating leg projected off `fwd` using the bond's ASW index conventions.
    let (idx_id, float_dc, float_freq) = asw_index_conventions(bond)?;
    let conv = ConventionRegistry::try_global()?.require_rate_index(idx_id)?;
    let float_dates = asw_leg_schedule(quote_date, horizon, float_freq, StubKind::ShortBack, None)?;
    if float_dates.len() < 2 {
        return Err(finstack_quant_core::Error::Validation(
            "I-spread multi-curve swap requires at least two floating schedule dates".into(),
        ));
    }
    let mut float_pv = finstack_quant_core::math::summation::NeumaierAccumulator::new();
    let mut prev = float_dates[0];
    for &d in &float_dates[1..] {
        let df_d = disc.df_on_date(d)? / df_start;
        let coupon_unit = if conv.kind == RateIndexKind::OvernightRfr {
            overnight_period_growth(
                fwd.as_ref(),
                prev,
                d,
                conv.day_count,
                &conv.fixing_calendar_id,
                None,
            )?
        } else {
            let yf = float_dc.year_fraction(prev, d, DayCountContext::default())?;
            asset_swap_projection_rate(fwd.as_ref(), prev, d, yf)? * yf
        };
        float_pv.add(coupon_unit * df_d)?;
        prev = d;
    }
    Ok(float_pv.get_total()? / fixed_annuity)
}

/// Date an I-spread or G-spread par rate runs to from the quote date: the exit
/// date of a workout path, or contractual maturity when the bond has none,
/// even when its final payment rolls past maturity.
///
/// # Arguments
///
/// * `bond` - Bond whose contractual maturity is the horizon without a workout.
/// * `workout_exit` - Last payment date of the workout path, `None` when the
///   bond has no exercise rights to work out to.
pub(crate) fn i_spread_horizon(bond: &Bond, workout_exit: Option<Date>) -> Date {
    workout_exit.unwrap_or(bond.maturity)
}

/// Interpolate the curve's swap calibration quotes at `maturity`, restating
/// each quote from its fixed-leg frequency to `yield_frequency` first.
fn interpolated_swap_quote_rate(
    disc: &DiscountCurve,
    quote_date: Date,
    maturity: Date,
    yield_frequency: Tenor,
) -> finstack_quant_core::Result<Option<f64>> {
    if !disc.matches_recorded_output()? {
        return Ok(None);
    }
    let Some(calibration) = disc.rate_calibration() else {
        return Ok(None);
    };
    let yield_periods = yield_frequency.payments_per_year()?;
    let mut swap_quotes = Vec::new();
    for quote in &calibration.quotes {
        let RateCalibrationQuote::Swap {
            index_id,
            pillar,
            rate,
            ..
        } = quote
        else {
            continue;
        };
        let time = match pillar {
            RateCalibrationPillar::Tenor(tenor) => tenor.to_years_approx(),
            RateCalibrationPillar::Date(date) => disc.day_count().year_fraction(
                disc.base_date(),
                *date,
                DayCountContext::default(),
            )?,
        };
        let swap_periods = ConventionRegistry::try_global()?
            .require_rate_index(index_id)?
            .default_fixed_leg_frequency
            .payments_per_year()?;
        let restated = yield_periods
            * growth::compound_rate(rate / swap_periods, swap_periods / yield_periods)?;
        swap_quotes.push((time, restated));
    }
    if swap_quotes.len() < 2 {
        return Ok(None);
    }
    swap_quotes.sort_by(|left, right| left.0.total_cmp(&right.0));

    let target = disc.day_count().year_fraction(
        quote_date,
        maturity,
        finstack_quant_core::dates::DayCountContext::default(),
    )?;
    let first_t = swap_quotes[0].0;
    let last_t = swap_quotes.last().map(|(t, _)| *t).unwrap_or(first_t);
    if target < first_t - 1e-12 || target > last_t + 1e-12 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "I-spread swap benchmark target tenor {target:.6}y lies outside calibrated swap quote \
             domain [{first_t:.6}y, {last_t:.6}y]; flat end-tenor clamping is disabled"
        )));
    }
    if target <= first_t {
        return Ok(Some(swap_quotes[0].1));
    }
    for pair in swap_quotes.windows(2) {
        let (t0, r0) = pair[0];
        let (t1, r1) = pair[1];
        if target <= t1 {
            let weight = (target - t0) / (t1 - t0);
            return Ok(Some(r0 + weight * (r1 - r0)));
        }
    }
    Ok(swap_quotes.last().map(|(_, rate)| *rate))
}

/// Whether `spec` is deterministic fixed cash (plain fixed, step-up, zero-coupon, or
/// amortizing over any of them), excluding floating-rate and custom schedules.
pub(crate) fn is_asw_fixed_spec(spec: &crate::bond::CashflowSpec) -> bool {
    match spec {
        crate::bond::CashflowSpec::Fixed(_)
        | crate::bond::CashflowSpec::StepUp(_)
        | crate::bond::CashflowSpec::ZeroCoupon(_) => true,
        crate::bond::CashflowSpec::Amortizing { base, .. } => is_asw_fixed_spec(base),
        crate::bond::CashflowSpec::Floating(_) | crate::bond::CashflowSpec::Custom(_) => false,
    }
}

/// Contractual principal schedule for a bullet or amortizing asset swap.
///
/// Rejects PIK capitalization and any non-repayment principal-like cashflow
/// (Decision #2 C1), while admitting bullet and amortizing bonds whose
/// remaining contractual repayments sum to settlement face `N_0` (A1/B1).
#[derive(Debug, Clone)]
pub(crate) struct AswPrincipalSchedule {
    /// Contractual outstanding principal `N_0` at settlement (strictly positive).
    pub(crate) settlement_face: f64,
    /// Contractual principal repayments strictly after settlement `(payment_date, amount)`.
    pub(crate) repayments: Vec<(Date, f64)>,
}

impl AswPrincipalSchedule {
    /// Build and validate the settlement-anchored principal schedule.
    pub(crate) fn from_schedule(
        bond: &Bond,
        schedule: &CashFlowSchedule,
        settlement: Date,
    ) -> finstack_quant_core::Result<Self> {
        // Refuse PIK capitalization anywhere on the bond's schedule (checking
        // both cash amount and non-cash `principal_delta`, since PIK rows carry
        // zero cash amount).
        if schedule.get_flows().iter().any(|flow| {
            flow.get_kind() == CFKind::Pik
                && (flow.get_amount().amount() != 0.0
                    || flow
                        .get_principal_delta()
                        .is_some_and(|delta| !delta.amount_decimal().is_zero()))
        }) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "asset swap spreads are not supported for PIK bond '{}'",
                bond.id.as_str()
            )));
        }

        let settlement_face = if let Some(opening) = schedule.get_opening() {
            let path = crate::bond::pricing::settlement::recovery_principal_path(schedule)?;
            crate::balance_path::balance_on(&path, settlement, opening.balance).amount()
        } else {
            bond.notional.amount()
        };
        if !settlement_face.is_finite() || settlement_face <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "asset swap spreads require positive principal outstanding at settlement for bond '{}', got {settlement_face}",
                bond.id.as_str()
            )));
        }

        let mut repayments = Vec::new();
        let mut total = finstack_quant_core::math::summation::NeumaierAccumulator::new();
        for flow in schedule.get_flows() {
            let amount = flow.get_amount().amount();
            if !flow.get_kind().is_principal_like() || amount == 0.0 {
                continue;
            }
            match flow.get_kind() {
                CFKind::Notional if amount < 0.0 => continue,
                CFKind::Notional | CFKind::Amortization => {
                    if amount < 0.0 {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "asset swap spreads do not support negative principal repayment on bond '{}'",
                            bond.id.as_str()
                        )));
                    }
                    if flow.get_date() > settlement {
                        repayments.push((flow.get_date(), amount));
                        total.add(amount)?;
                    }
                }
                _ => {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "asset swap spreads do not support {:?} principal events on bond '{}'",
                        flow.get_kind(),
                        bond.id.as_str()
                    )));
                }
            }
        }
        repayments.sort_by_key(|(date, _)| *date);
        let repaid = total.get_total()?;
        let tol = 1e-9 * settlement_face.max(1.0);
        if (repaid - settlement_face).abs() > tol {
            return Err(finstack_quant_core::Error::Validation(format!(
                "asset swap spreads require remaining principal repayments ({repaid}) to match settlement face ({settlement_face}) for bond '{}'",
                bond.id.as_str()
            )));
        }
        Ok(Self {
            settlement_face,
            repayments,
        })
    }

    /// Outstanding principal `N_{i-1}` at the start of an accrual period
    /// beginning on `date` (after all repayments on `<= date`).
    pub(crate) fn outstanding_after(&self, date: Date) -> f64 {
        let repaid: f64 = self
            .repayments
            .iter()
            .filter(|(d, _)| *d <= date)
            .map(|(_, amt)| *amt)
            .sum();
        (self.settlement_face - repaid).max(0.0)
    }

    /// Final contractual principal repayment date.
    pub(crate) fn final_date(&self) -> Option<Date> {
        self.repayments.last().map(|(d, _)| *d)
    }
}

/// Prepared buyer-side asset-swap leg components in bond currency, discounted
/// to the settlement date `S` (VALUATIONS-BONDS-13 & Decision #2 A1/B1/C1).
#[derive(Debug, Clone, Copy)]
pub(crate) struct AssetSwapTerms {
    /// Outstanding principal `N_0` at settlement (strictly positive).
    pub(crate) settlement_face: f64,
    /// Settlement PV of buyer-entitled signed fixed bond coupons `C_pv`.
    pub(crate) coupon_pv: f64,
    /// Settlement PV of contractual principal repayments `A_pv = Σ A_j D(S, p_j^A)`.
    pub(crate) principal_pv: f64,
    /// Settlement PV of amortizing floating base coupons `F_amort = Σ N_{i-1} u_i D(S, p_i)`.
    pub(crate) float_pv: f64,
    /// Amortizing floating spread annuity `Ann_amort = Σ N_{i-1} a_i D(S, p_i)` (strictly positive).
    pub(crate) float_annuity: f64,
}

impl AssetSwapTerms {
    fn residual_budget(&self) -> f64 {
        1e-9 * self.settlement_face.max(1.0)
    }

    /// Buyer-side Par ASW spread `s_par` (decimal) for whole-position dirty `dirty`.
    ///
    /// Residual: `F_amort + s · Ann_amort − C_pv − (N_0 − P) = 0`.
    pub(crate) fn par_spread(&self, dirty: f64) -> finstack_quant_core::Result<f64> {
        if !dirty.is_finite() || dirty <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "ASW par spread requires finite positive dirty settlement amount, got {dirty}"
            )));
        }
        let s =
            (self.coupon_pv + self.settlement_face - dirty - self.float_pv) / self.float_annuity;
        if !s.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "ASW par spread is not finite".into(),
            ));
        }
        let residual = self.float_pv + s * self.float_annuity
            - self.coupon_pv
            - (self.settlement_face - dirty);
        if residual.abs() > self.residual_budget() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "ASW par spread failed residual check: {residual}"
            )));
        }
        Ok(s)
    }

    /// Buyer-side Par ASW inverse: whole-position dirty settlement amount `P`
    /// from decimal `spread` (Decision #2 A1).
    ///
    /// `P = N_0 + C_pv − F_amort − s · Ann_amort`.
    pub(crate) fn dirty_from_par_spread(&self, spread: f64) -> finstack_quant_core::Result<f64> {
        if !spread.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "ASW par spread must be finite, got {spread}"
            )));
        }
        let dirty =
            self.settlement_face + self.coupon_pv - self.float_pv - spread * self.float_annuity;
        if !dirty.is_finite() || dirty <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "ASW par spread implies non-positive or non-finite dirty price ({dirty})"
            )));
        }
        let residual = self.float_pv + spread * self.float_annuity
            - self.coupon_pv
            - (self.settlement_face - dirty);
        if residual.abs() > self.residual_budget() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "ASW par spread inverse failed residual check: {residual}"
            )));
        }
        Ok(dirty)
    }

    /// Buyer-side Market (Proceeds) ASW spread `s_mkt` (decimal) for dirty `dirty`.
    ///
    /// Pro-rata amortizing residual (Decision #2 B1):
    /// `(P / N_0)(F_amort + s · Ann_amort) − C_pv − (1 − P / N_0) · A_pv = 0`.
    pub(crate) fn market_spread(&self, dirty: f64) -> finstack_quant_core::Result<f64> {
        if !dirty.is_finite() || dirty <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "ASW market spread requires finite positive dirty settlement amount, got {dirty}"
            )));
        }
        let scale = dirty / self.settlement_face;
        let denom = scale * self.float_annuity;
        if !denom.is_finite() || denom <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "ASW market spread requires strictly positive floating-leg annuity".into(),
            ));
        }
        let s =
            (self.coupon_pv + (1.0 - scale) * self.principal_pv - scale * self.float_pv) / denom;
        if !s.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "ASW market spread is not finite".into(),
            ));
        }
        let residual = scale * (self.float_pv + s * self.float_annuity)
            - self.coupon_pv
            - (1.0 - scale) * self.principal_pv;
        if residual.abs() > self.residual_budget() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "ASW market spread failed residual check: {residual}"
            )));
        }
        Ok(s)
    }

    /// Buyer-side Market (Proceeds) ASW inverse: dirty settlement amount `P`
    /// from decimal `spread`.
    ///
    /// `P = (C_pv + A_pv) / [(A_pv + F_amort + s · Ann_amort) / N_0]`.
    pub(crate) fn dirty_from_market_spread(&self, spread: f64) -> finstack_quant_core::Result<f64> {
        if !spread.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "ASW market spread must be finite, got {spread}"
            )));
        }
        let numer = self.coupon_pv + self.principal_pv;
        let denom = (self.principal_pv + self.float_pv + spread * self.float_annuity)
            / self.settlement_face;
        if !denom.is_finite() || denom == 0.0 {
            let reason = if numer == 0.0 {
                "ASW market inverse is non-unique (zero numerator and zero denominator)"
            } else {
                "ASW market inverse has no solution (zero denominator with non-zero numerator)"
            };
            return Err(finstack_quant_core::Error::Validation(reason.into()));
        }
        let dirty = numer / denom;
        if !dirty.is_finite() || dirty <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "ASW market spread implies non-positive or non-finite dirty amount: {dirty}"
            )));
        }
        let scale = dirty / self.settlement_face;
        let residual = scale * (self.float_pv + spread * self.float_annuity)
            - self.coupon_pv
            - (1.0 - scale) * self.principal_pv;
        if residual.abs() > self.residual_budget() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "ASW market inverse failed residual check: {residual}"
            )));
        }
        Ok(dirty)
    }
}

/// Whether the bond's principal schedule is admitted by asset-swap pricing
/// (bullet or amortizing, excluding PIK and unsupported principal-like events).
pub(crate) fn has_supported_asw_principal(
    bond: &Bond,
    market: &MarketContext,
    as_of: Date,
    settlement: Date,
) -> finstack_quant_core::Result<bool> {
    let schedule = bond.full_cashflow_schedule(market, as_of)?;
    Ok(AswPrincipalSchedule::from_schedule(bond, &schedule, settlement).is_ok())
}

/// Refuse an asset swap spread on a bond with PIK or mismatched principal.
pub(crate) fn require_asw_principal(
    bond: &Bond,
    market: &MarketContext,
    as_of: Date,
    settlement: Date,
) -> finstack_quant_core::Result<AswPrincipalSchedule> {
    let schedule = bond.full_cashflow_schedule(market, as_of)?;
    AswPrincipalSchedule::from_schedule(bond, &schedule, settlement)
}

/// Compute exact overnight compounded base growth `u_i = Π_j (1 + r_{ij} w_{ij}) − 1`
/// over `[start, end)` using the index fixing calendar and day-count basis.
fn overnight_period_growth(
    fwd: &ForwardCurve,
    start: Date,
    end: Date,
    basis_day_count: DayCount,
    fixing_calendar_id: &str,
    seasoned: Option<(&MarketContext, Date, &finstack_quant_core::types::IndexId)>,
) -> finstack_quant_core::Result<f64> {
    use finstack_quant_core::dates::DateExt;

    let basis = finstack_quant_cashflows::builder::overnight_day_count_basis(basis_day_count)?;
    let cal = finstack_quant_core::dates::calendar_by_id_strict(fixing_calendar_id)?;
    let mut factor = 1.0_f64;
    let mut obs = start;
    while obs < end {
        let fixing_date = if cal.is_business_day(obs)? {
            obs
        } else {
            // Non-business start dates use the preceding good business day's fixing.
            obs.add_business_days(-1, cal)?
        };
        let next = obs.add_business_days(1, cal)?;
        let eff_end = next.min(end);
        let weight = (eff_end - obs).whole_days() as f64 / basis;
        let rate = match seasoned {
            Some((market, as_of, index)) if fixing_date < as_of => {
                let fixing_id =
                    finstack_quant_core::market_data::fixings::fixing_series_id(index.as_str());
                let fixings = market.get_series(&fixing_id).map_err(|_| {
                    finstack_quant_core::Error::Validation(format!(
                        "Seasoned overnight asset swap requires historical fixing series '{}' for value date {}",
                        fixing_id, fixing_date
                    ))
                })?;
                fixings.get_value_exact(fixing_date)?
            }
            _ => {
                let fixing_next = fixing_date.add_business_days(1, cal)?;
                finstack_quant_cashflows::builder::project_overnight_rate(
                    fwd,
                    fixing_date,
                    fixing_next,
                    basis,
                )?
            }
        };
        let step_factor = 1.0 + rate * weight;
        if !step_factor.is_finite() || step_factor <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "overnight asset-swap accrual factor must be positive and finite, got {step_factor}"
            )));
        }
        factor *= step_factor;
        obs = eff_end;
    }
    Ok(factor - 1.0)
}

/// Explicit multi-curve swap discounting and floating-leg schedule terms for
/// bond asset swaps (VALUATIONS-BONDS-13 §4–§5).
///
/// Every field is optional with serde defaults preserving backward
/// compatibility with single-curve and bond-inherited defaults:
/// - `swap_discount_curve_id`: distinct swap/collateral discount curve used to
///   discount both swap legs and terminal principal exchanges (defaults to
///   `bond.discount_curve_id` when `None`).
/// - `float_forward_curve_id` / `float_index_id`: explicit floating projection
///   curve and rate index (required for multi-curve projection; eliminates
///   discount-factor telescoping).
/// - `float_spread_bp`: contractual floating-leg spread in basis points.
/// - `float_frequency`, `float_day_count`, `float_stub`, `float_calendar_id`,
///   `float_business_day_convention`: explicit floating-leg schedule terms
///   rather than inheriting `StubKind::ShortBack` and the bond's coupon
///   calendar/BDC.
/// - `seasoned_start`: optional swap effective date preceding settlement for a
///   seasoned asset swap.
#[derive(
    Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(default)]
pub struct AswSwapLegSpec {
    /// Distinct swap/collateral discount curve identifier (defaults to `bond.discount_curve_id`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swap_discount_curve_id: Option<finstack_quant_core::types::CurveId>,
    /// Explicit floating-leg forward projection curve identifier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub float_forward_curve_id: Option<finstack_quant_core::types::CurveId>,
    /// Explicit floating-leg rate index identifier (for term/overnight conventions & fixings).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub float_index_id: Option<finstack_quant_core::types::IndexId>,
    /// Contractual floating-leg spread in basis points added to projected rates.
    #[serde(default)]
    pub float_spread_bp: f64,
    /// Explicit floating-leg reset/payment frequency.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub float_frequency: Option<Tenor>,
    /// Explicit floating-leg accrual day count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub float_day_count: Option<DayCount>,
    /// Explicit floating-leg stub rule (defaults to `StubKind::ShortBack`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub float_stub: Option<StubKind>,
    /// Explicit floating-leg holiday calendar identifier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub float_calendar_id: Option<finstack_quant_core::types::CalendarId>,
    /// Explicit floating-leg business-day convention.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub float_business_day_convention: Option<BusinessDayConvention>,
    /// Optional swap effective date preceding settlement for a seasoned ASW.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub seasoned_start: Option<Date>,
}

pub(crate) fn build_asset_swap_terms(
    bond: &Bond,
    market: &MarketContext,
    settlement: Date,
    as_of: Date,
    forward_override: Option<(&ForwardCurve, f64, Option<DayCount>)>,
    seasoned_start: Option<Date>,
    workout_end: Option<(Date, &[(Date, finstack_quant_core::money::Money)])>,
) -> finstack_quant_core::Result<AssetSwapTerms> {
    let spec = AswSwapLegSpec {
        seasoned_start,
        ..AswSwapLegSpec::default()
    };
    build_asset_swap_terms_with_spec(
        bond,
        market,
        settlement,
        as_of,
        &spec,
        forward_override,
        workout_end,
    )
}

/// Build buyer-side asset-swap terms with explicit multi-curve swap
/// discounting and floating-leg schedule conventions (VALUATIONS-BONDS-13 §4–§5).
pub(crate) fn build_asset_swap_terms_with_spec(
    bond: &Bond,
    market: &MarketContext,
    settlement: Date,
    as_of: Date,
    spec: &AswSwapLegSpec,
    forward_override: Option<(&ForwardCurve, f64, Option<DayCount>)>,
    workout_end: Option<(Date, &[(Date, finstack_quant_core::money::Money)])>,
) -> finstack_quant_core::Result<AssetSwapTerms> {
    let params_opt = bond.cashflow_spec.try_schedule();
    let swap_disc_id = spec
        .swap_discount_curve_id
        .as_ref()
        .unwrap_or(&bond.discount_curve_id);
    let disc = market.get_discount(swap_disc_id)?;
    if settlement >= bond.maturity || bond.notional.amount() <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "ASW requires positive face and remaining payments after settlement".into(),
        ));
    }
    let df_settlement = disc.df_on_date(settlement)?;
    let schedule = bond.full_cashflow_schedule(market, as_of)?;
    let ex_coupon = bond.ex_terms();

    let (principal, coupon_pv, end_date) = if let Some((exit_date, flows)) = workout_end {
        if exit_date <= settlement {
            return Err(finstack_quant_core::Error::Validation(
                "ASW workout exit must be after settlement".into(),
            ));
        }
        // Reject PIK bonds even on workout exits.
        if schedule.get_flows().iter().any(|f| {
            f.get_kind() == CFKind::Pik
                && (f.get_amount().amount() != 0.0
                    || f.get_principal_delta()
                        .is_some_and(|delta| !delta.amount_decimal().is_zero()))
        }) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "asset swap spreads are not supported for PIK bond '{}'",
                bond.id.as_str()
            )));
        }
        let settlement_face = if let Some(opening) = schedule.get_opening() {
            let path = crate::bond::pricing::settlement::recovery_principal_path(&schedule)?;
            crate::balance_path::balance_on(&path, settlement, opening.balance).amount()
        } else {
            bond.notional.amount()
        };
        if !settlement_face.is_finite() || settlement_face <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "asset swap spreads require positive principal outstanding at settlement for bond '{}', got {settlement_face}",
                bond.id.as_str()
            )));
        }
        // Separate contractual intermediate principal repayments (`d < exit_date`)
        // from coupon/premium cash so amortizing notionals and pro-rata market
        // ASW principal exchanges remain exact.
        let mut intermediate_by_date = std::collections::BTreeMap::<Date, f64>::new();
        for flow in schedule.get_flows() {
            let amount = flow.get_amount().amount();
            if flow.get_date() > settlement
                && flow.get_date() < exit_date
                && flow.get_kind().is_principal_like()
                && amount > 0.0
            {
                *intermediate_by_date.entry(flow.get_date()).or_default() += amount;
            }
        }
        let mut repayments = Vec::new();
        let mut intermediate_repaid =
            finstack_quant_core::math::summation::NeumaierAccumulator::new();
        for (&d, &amt) in &intermediate_by_date {
            repayments.push((d, amt));
            intermediate_repaid.add(amt)?;
        }
        let remaining_principal = (settlement_face - intermediate_repaid.get_total()?).max(0.0);
        if remaining_principal > 0.0 {
            repayments.push((exit_date, remaining_principal));
        }

        let mut c_pv = finstack_quant_core::math::summation::NeumaierAccumulator::new();
        let mut remaining_to_strip = intermediate_by_date;
        let mut final_amt = 0.0_f64;
        for (d, m) in flows {
            if *d <= settlement {
                continue;
            }
            if *d == exit_date {
                final_amt += m.amount();
            } else {
                let mut cash_amt = m.amount();
                if let Some(prin_left) = remaining_to_strip.get_mut(d)
                    && *prin_left > 0.0
                {
                    let strip = cash_amt.min(*prin_left);
                    cash_amt -= strip;
                    *prin_left -= strip;
                }
                if cash_amt != 0.0 {
                    c_pv.add(cash_amt * disc.df_on_date(*d)? / df_settlement)?;
                }
            }
        }
        // Check ex-coupon detachment errors cleanly (never swallow errors).
        for f in schedule.get_flows() {
            if f.get_date() == exit_date
                && f.get_kind().is_coupon()
                && let Some(rule) = ex_coupon
            {
                let _ = rule.is_detached(f.get_date(), settlement)?;
            }
        }
        // Any excess above par principal retired at `exit_date` (coupon, call
        // premium, or inter-coupon accrued) stays in `c_pv` rather than scaling
        // with `(1 - P / N_0)` in pro-rata market ASW.
        let exit_non_principal = final_amt - remaining_principal;
        c_pv.add(exit_non_principal * disc.df_on_date(exit_date)? / df_settlement)?;
        let principal = AswPrincipalSchedule {
            settlement_face,
            repayments,
        };
        (principal, c_pv.get_total()?, exit_date)
    } else {
        let principal = AswPrincipalSchedule::from_schedule(bond, &schedule, settlement)?;
        let mut c_pv = finstack_quant_core::math::summation::NeumaierAccumulator::new();
        for flow in schedule
            .get_flows()
            .iter()
            .filter(|flow| flow.get_date() > settlement)
        {
            if flow.get_kind().is_coupon() {
                if let Some(rule) = ex_coupon
                    && rule.is_detached(flow.get_date(), settlement)?
                {
                    continue;
                }
                c_pv.add(
                    flow.get_amount().amount() * disc.df_on_date(flow.get_date())? / df_settlement,
                )?;
            }
        }
        let end_date = principal.final_date().unwrap_or(bond.maturity);
        (principal, c_pv.get_total()?, end_date)
    };

    let mut p_pv = finstack_quant_core::math::summation::NeumaierAccumulator::new();
    for (d, amt) in &principal.repayments {
        p_pv.add(*amt * disc.df_on_date(*d)? / df_settlement)?;
    }
    let principal_pv = p_pv.get_total()?;

    // Resolve floating-leg conventions and curve (VALUATIONS-BONDS-13 §4–§5).
    let owned_fwd = if forward_override.is_none() {
        spec.float_forward_curve_id
            .clone()
            .or_else(|| {
                bond.instrument_pricing_overrides
                    .model_config
                    .asw_forward_curve_id
                    .clone()
            })
            .map(|id| market.get_forward(&id))
            .transpose()?
    } else {
        None
    };
    let (fwd_ref, float_spread_bp): (&ForwardCurve, f64) = match forward_override {
        Some((fwd, spread_bp, _)) => (fwd, spread_bp),
        None => {
            let fwd = owned_fwd.as_deref().ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "ASW for bond '{}' requires an explicit forward projection curve \
                     (set instrument_pricing_overrides.model_config.asw_forward_curve_id or \
                     AswSwapLegSpec::float_forward_curve_id); single-curve discount-factor telescoping is disabled",
                    bond.id.as_str()
                ))
            })?;
            (fwd, spec.float_spread_bp)
        }
    };
    let index_opt = spec.float_index_id.as_ref().or(bond
        .instrument_pricing_overrides
        .model_config
        .asw_index_id
        .as_ref());
    let (default_float_dc, default_float_freq, overnight_info) = if let Some(idx_id) = index_opt {
        let conv = ConventionRegistry::try_global()?.require_rate_index(idx_id)?;
        let on_info = if conv.kind == RateIndexKind::OvernightRfr {
            Some((idx_id, conv.day_count, conv.fixing_calendar_id.clone()))
        } else {
            None
        };
        (conv.day_count, conv.default_payment_frequency, on_info)
    } else if let (Some(day_count), Some(frequency)) = (spec.float_day_count, spec.float_frequency)
    {
        (day_count, frequency, None)
    } else {
        let (id, basis, frequency) = asw_index_conventions(bond)?;
        let conv = ConventionRegistry::try_global()?.require_rate_index(id)?;
        let on_info = if conv.kind == RateIndexKind::OvernightRfr {
            Some((id, conv.day_count, conv.fixing_calendar_id.clone()))
        } else {
            None
        };
        (basis, frequency, on_info)
    };
    let float_day_count = spec.float_day_count.unwrap_or(default_float_dc);
    let float_frequency = spec.float_frequency.unwrap_or(default_float_freq);
    let float_stub = spec.float_stub.unwrap_or(StubKind::ShortBack);
    let float_bdc = spec
        .float_business_day_convention
        .or_else(|| bond.cashflow_spec.business_day_convention())
        .unwrap_or(finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing);

    let leg_start = spec.seasoned_start.unwrap_or(settlement);
    let cal_id = spec
        .float_calendar_id
        .as_ref()
        .map(|id| id.as_str())
        .or_else(|| params_opt.and_then(|p| p.get_calendar_id().map(|id| id.as_str())))
        .or_else(|| bond.cashflow_spec.calendar_id());
    let calendar = cal_id
        .map(finstack_quant_core::dates::calendar_by_id_strict)
        .transpose()?;
    let float_schedule = asw_leg_schedule(
        leg_start,
        end_date,
        float_frequency,
        float_stub,
        calendar.map(|cal| (float_bdc, cal)),
    )?;
    if float_schedule.len() < 2 {
        return Err(finstack_quant_core::Error::Validation(
            "ASW requires at least two floating-leg schedule dates".into(),
        ));
    }

    let seasoned = if spec.seasoned_start.is_some() {
        index_opt.map(|id| (market, as_of, id))
    } else {
        None
    };

    let mut float_pv = finstack_quant_core::math::summation::NeumaierAccumulator::new();
    let mut float_ann = finstack_quant_core::math::summation::NeumaierAccumulator::new();
    let spread = float_spread_bp * 1e-4;
    let icma_grid = if float_day_count == DayCount::ActActIsma {
        let coupon_period = finstack_quant_cashflows::builder::icma_coupon_period(
            float_schedule[0],
            float_schedule[1],
            float_frequency,
            float_stub,
            finstack_quant_core::dates::GridMode::Natural,
            leg_start,
        )?;
        Some(finstack_quant_cashflows::builder::IcmaGrid {
            coupon_period,
            anchor: leg_start,
        })
    } else {
        None
    };
    let mut prev = float_schedule[0];
    for &d in &float_schedule[1..] {
        let period_notional = principal.outstanding_after(prev);
        let yf = if float_day_count == DayCount::Act365L {
            float_day_count.year_fraction(
                prev,
                d,
                DayCountContext {
                    frequency: Some(float_frequency),
                    coupon_period: Some((prev, d)),
                    ..DayCountContext::default()
                },
            )?
        } else {
            finstack_quant_cashflows::builder::icma_year_fraction(
                float_day_count,
                Some(float_frequency),
                icma_grid,
                prev,
                d,
            )?
        };
        let df_d = disc.df_on_date(d)? / df_settlement;
        let base_coupon_unit = if let Some((idx, on_dc, ref cal_id)) = overnight_info {
            let s = seasoned.or(Some((market, as_of, idx)));
            overnight_period_growth(fwd_ref, prev, d, on_dc, cal_id, s)?
        } else {
            let fwd_rate = match seasoned {
                Some((mkt, as_of_d, index)) if prev < as_of_d => {
                    let fixing_id =
                        finstack_quant_core::market_data::fixings::fixing_series_id(index.as_str());
                    let fixings = mkt.get_series(&fixing_id).map_err(|_| {
                        finstack_quant_core::Error::Validation(format!(
                            "Seasoned asset swap requires historical fixing series '{}' for reset date {}",
                            fixing_id, prev
                        ))
                    })?;
                    fixings.get_value_exact(prev)?
                }
                _ => asset_swap_projection_rate(fwd_ref, prev, d, yf)?,
            };
            fwd_rate * yf
        };
        float_pv.add(period_notional * (base_coupon_unit + spread * yf) * df_d)?;
        float_ann.add(period_notional * yf * df_d)?;
        prev = d;
    }

    let float_annuity = float_ann.get_total()?;
    if !float_annuity.is_finite() || float_annuity <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "ASW floating-leg annuity must be finite and strictly positive".into(),
        ));
    }
    Ok(AssetSwapTerms {
        settlement_face: principal.settlement_face,
        coupon_pv,
        principal_pv,
        float_pv: float_pv.get_total()?,
        float_annuity,
    })
}

/// Coupon PV and independent floating-leg PV/annuity, all per original face
/// and discounted to the settlement date. Retained for internal unit tests;
/// delegates to [`build_asset_swap_terms`].
#[cfg(test)]
pub(crate) fn settlement_asw_components(
    bond: &Bond,
    market: &MarketContext,
    settlement: Date,
    as_of: Date,
) -> finstack_quant_core::Result<(f64, f64, f64)> {
    let terms = build_asset_swap_terms(bond, market, settlement, as_of, None, None, None)?;
    let n0 = terms.settlement_face;
    // Per-unit coupon PV net of amortizing principal exchange adjustment.
    Ok((
        terms.coupon_pv / n0,
        terms.float_pv / n0,
        terms.float_annuity / n0,
    ))
}

/// Asset-swap leg boundary dates from `start` to `end` on `frequency` rolls.
///
/// Dates are generated by [`Schedule::builder`] under `stub` and left on the
/// unadjusted roll grid unless `adjustment` supplies a business-day
/// convention and calendar, in which case every boundary (start and end
/// included) is rolled onto a business day.
///
/// # Arguments
///
/// * `start` - First boundary (quote date or swap effective date).
/// * `end` - Last boundary (maturity or workout date); must be after `start`.
/// * `frequency` - Roll frequency of the leg.
/// * `stub` - Stub rule when `start..end` is not a whole number of periods.
/// * `adjustment` - Optional business-day convention and calendar applied to
///   every boundary.
pub(crate) fn asw_leg_schedule(
    start: Date,
    end: Date,
    frequency: Tenor,
    stub: StubKind,
    adjustment: Option<(BusinessDayConvention, &dyn HolidayCalendar)>,
) -> finstack_quant_core::Result<Vec<Date>> {
    if start >= end {
        return Err(finstack_quant_core::Error::Validation(format!(
            "ASW schedule requires start before end: start={start}, end={end}"
        )));
    }
    // Only the raw natural grid is taken here; the optional adjustment is
    // applied below.
    let dates = Schedule::builder(start, end)?
        .frequency(frequency)
        .stub_rule(stub)
        .grid(finstack_quant_core::dates::GridMode::Natural)
        .unadjusted()
        .build()?
        .into_iter();
    let Some((convention, calendar)) = adjustment else {
        return Ok(dates.collect());
    };
    let mut adjusted = dates
        .map(|date| finstack_quant_core::dates::adjust(date, convention, calendar))
        .collect::<finstack_quant_core::Result<Vec<_>>>()?;
    adjusted.sort();
    adjusted.dedup();
    Ok(adjusted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::dates::{DayCount, Tenor};
    use time::macros::date;

    #[test]
    fn floating_asset_swap_uses_contractual_accrual_with_a_different_curve_clock() {
        let start = date!(2025 - 04 - 02);
        let end = date!(2025 - 07 - 02);
        let disc = DiscountCurve::builder("USD-DISC")
            .base_date(start)
            .knots([(0.0, 1.0), (1.0, 1.0)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("zero discounting");
        let fwd = ForwardCurve::builder("USD-INDEX")
            .base_date(start)
            .day_count(DayCount::Act365F)
            .knots([
                (0.0, 1.0),
                (0.125, 0.994779300469571),
                (0.25, 0.989122096974591),
                (0.375, 0.983036159174808),
                (0.5, 0.97652981169682),
                (0.625, 0.969611915164818),
                (0.75, 0.962291846100762),
                (0.875, 0.954579475757754),
                (1.0, 0.946485147953484),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("forward curve");
        let spread_bp = 125.0;
        // 91 ACT/360 days. The 91/365 log-linear forward factor
        // and 125 bp contractual margin give this per-unit cash payment.
        let accrual = 0.25277777777777777;
        let (pv, annuity) = floating_leg_pv_and_annuity(
            &disc,
            &fwd,
            DayCount::Act360,
            &[start, end],
            spread_bp,
            None,
        )
        .expect("floating asset swap");
        assert!((annuity - accrual).abs() < 1e-14);
        assert!((pv - 0.014125662167211511).abs() < 1e-14);
    }

    #[test]
    fn act365l_annuity_preserves_annual_coupon_denominators_across_slices() {
        let schedule = [
            date!(2023 - 03 - 01),
            date!(2024 - 03 - 01),
            date!(2025 - 03 - 01),
        ];
        let disc = DiscountCurve::builder("ACT365L-ANNUITY")
            .base_date(schedule[0])
            .day_count(DayCount::Act365F)
            .knots([
                (0.0, 1.0),
                (1.0027397260273974, 0.97),
                (2.0027397260273974, 0.93),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");
        let annuity = fixed_leg_annuity(
            &disc,
            DayCount::Act365L,
            Some(Tenor::annual()),
            &schedule,
            None,
        )
        .expect("annual ACT/365L annuity");
        assert!((annuity - 1.90).abs() < 1e-14);

        // The first slice is 92 days in each contract year, followed
        // by 274 days on the 366 clock and 273 days on the 365 clock.
        for (start, end, split, expected_first, expected_second) in [
            (
                schedule[0],
                schedule[1],
                date!(2023 - 06 - 01),
                0.25136612021857924,
                0.7486338797814208,
            ),
            (
                schedule[1],
                schedule[2],
                date!(2024 - 06 - 01),
                0.25205479452054796,
                0.7479452054794521,
            ),
        ] {
            let context = DayCountContext {
                frequency: Some(Tenor::annual()),
                coupon_period: Some((start, end)),
                ..DayCountContext::default()
            };
            let first = DayCount::Act365L
                .year_fraction(start, split, context)
                .expect("first slice");
            let second = DayCount::Act365L
                .year_fraction(split, end, context)
                .expect("second slice");
            assert!((first - expected_first).abs() < 1e-14);
            assert!((second - expected_second).abs() < 1e-14);
        }
        // ACT/365L takes its denominator from each coupon's end year; no
        // frequency is needed.
        let without_frequency = fixed_leg_annuity(&disc, DayCount::Act365L, None, &schedule, None)
            .expect("ACT/365L annuity without a frequency");
        assert!((without_frequency - annuity).abs() < 1e-14);
    }

    #[test]
    fn act365l_annuity_uses_actual_stub_and_nonannual_boundaries() {
        // 306 and 397 days ending in 2025, then 92 ending in 2024.
        for (start, end, frequency, expected) in [
            (
                date!(2024 - 03 - 01),
                date!(2025 - 01 - 01),
                Tenor::annual(),
                0.8383561643835616,
            ),
            (
                date!(2023 - 12 - 01),
                date!(2025 - 01 - 01),
                Tenor::annual(),
                1.0876712328767124,
            ),
            (
                date!(2024 - 03 - 01),
                date!(2024 - 06 - 01),
                Tenor::quarterly(),
                0.25136612021857924,
            ),
        ] {
            let disc = DiscountCurve::builder("ACT365L-STUB-ANNUITY")
                .base_date(start)
                .day_count(DayCount::Act365F)
                .knots([(0.0, 1.0), (3.0, 1.0)])
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("flat curve");
            let annuity = fixed_leg_annuity(
                &disc,
                DayCount::Act365L,
                Some(frequency),
                &[start, end],
                None,
            )
            .expect("ACT/365L annuity");
            assert!((annuity - expected).abs() < 1e-14, "{start} -> {end}");
        }
    }

    #[test]
    fn shocked_discount_curve_drops_stale_swap_calibration_quotes_for_par_rate() {
        use finstack_quant_core::currency::Currency;
        use finstack_quant_core::dates::StubKind;
        use finstack_quant_core::market_data::bumps::{BumpSpec, Bumpable};
        use finstack_quant_core::market_data::term_structures::{
            RateCalibrationCurveRole, RateCalibrationMethod, RateCalibrationPillar,
            RateCalibrationQuote, RateCalibrationRecipe,
        };
        use finstack_quant_core::money::Money;
        use finstack_quant_core::types::{CurveId, IndexId, Rate};

        let base = date!(2025 - 01 - 02);
        let maturity = date!(2030 - 01 - 02);
        let recipe = RateCalibrationRecipe {
            execution:
                finstack_quant_core::market_data::term_structures::RateCalibrationOrigin::Benchmark,
            currency: Currency::USD,
            method: RateCalibrationMethod::Bootstrap,
            curve_day_count: DayCount::Act365F,
            ois_compounding: None,
            role: RateCalibrationCurveRole::Discount {
                projection_curve_id: CurveId::new("USD-OIS"),
            },
            quotes: vec![
                RateCalibrationQuote::Swap {
                    index_id: IndexId::new("USD-SOFR-OIS"),
                    pillar: RateCalibrationPillar::Tenor(Tenor::parse("2Y").expect("2Y")),
                    rate: 0.04,
                    spread_decimal: None,
                },
                RateCalibrationQuote::Swap {
                    index_id: IndexId::new("USD-SOFR-OIS"),
                    pillar: RateCalibrationPillar::Tenor(Tenor::parse("5Y").expect("5Y")),
                    rate: 0.04,
                    spread_decimal: None,
                },
            ],
        };
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(base)
            .day_count(DayCount::Act365F)
            .knots([
                (0.0, 1.0),
                (2.0, 0.9231163463866358),
                (5.0, 0.8187307530779818),
            ])
            .rate_calibration(recipe)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("calibrated curve");
        let bond = {
    let __issue = base;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.05).expect("valid coupon rate");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::None,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        crate::bond::Bond::builder()
            .id("TEST-BOND".into())
            .notional(Money::new(1_000_000.0, Currency::USD).expect("valid notional"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(crate::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .expect("fixed bond");

        let base_par = government_par_rate(&bond, &disc, base, maturity).expect("base par rate");
        let shocked_disc = disc
            .apply_bump(BumpSpec::parallel_bp(100.0))
            .expect("100bp parallel bump");
        assert!(shocked_disc.rate_calibration().is_none());
        let shocked_par =
            government_par_rate(&bond, &shocked_disc, base, maturity).expect("shocked par rate");
        assert!(
            shocked_par > base_par + 0.008,
            "shocked par rate must move with discount factors instead of reading stale swap quotes: base={base_par}, shocked={shocked_par}"
        );
    }

    #[test]
    fn settlement_asw_components_aligns_terminal_df_to_bdc_adjusted_maturity() {
        use finstack_quant_core::currency::Currency;
        use finstack_quant_core::money::Money;
        // 2027-01-16 is a Saturday; Following shifts the final payment to Monday 2027-01-18.
        let issue = date!(2025 - 01 - 16);
        let maturity = date!(2027 - 01 - 16);
        let adjusted_end = date!(2027 - 01 - 18);

        let mut spec = crate::bond::CashflowSpec::fixed(0.04, Tenor::annual(), DayCount::Thirty360)
            .expect("spec");
        spec.try_schedule_mut()
            .expect("fixed schedule")
            .update(|input| {
                input.business_day_convention =
                    finstack_quant_core::dates::BusinessDayConvention::Following
            })
            .expect("valid adjustment");
        let mut bond = Bond::builder()
            .id("ASW-WEEKEND".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(issue)
            .maturity(maturity)
            .cashflow_spec(spec)
            .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
                std::num::NonZeroU32::MIN,
            ))
            .discount_curve_id("USD-OIS".into())
            .build()
            .expect("bond");
        bond.instrument_pricing_overrides
            .model_config
            .asw_forward_curve_id = Some("USD-SOFR-3M".into());
        bond.instrument_pricing_overrides.model_config.asw_index_id = Some("USD-SOFR-3M".into());
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(issue)
            .day_count(DayCount::Act365F)
            .knots([
                (0.0, 1.0),
                (1.0, 0.96),
                (2.0, 0.92),
                (2.0054794520547947, 0.919),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("disc");
        let fwd = ForwardCurve::builder("USD-SOFR-3M")
            .base_date(issue)
            .day_count(DayCount::Act365F)
            .knots([
                (0.0, 1.0),
                (1.0, 0.96),
                (2.0, 0.92),
                (2.0054794520547947, 0.919),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("fwd");
        let market = MarketContext::new()
            .insert(disc)
            .expect("market")
            .insert(fwd)
            .expect("fwd");

        let (coupon_pv, _, _) =
            settlement_asw_components(&bond, &market, issue, issue).expect("settlement asw");
        let sched = bond
            .full_cashflow_schedule(&market, bond.issue_date)
            .expect("schedule");
        assert!(sched.coupons().any(|f| f.get_date() == adjusted_end));
        // Per USD 1, the two 4% coupons contribute 0.03840 and 0.03676.
        let expected_coupon_pv = 0.07516;
        // With par notional, principal_pv == df(adjusted_end) == df_maturity, so net principal cancels to 0.
        assert!(
            (coupon_pv - expected_coupon_pv).abs() < 1e-12,
            "coupon_pv ({coupon_pv}) must match pure coupon PV ({expected_coupon_pv}) because df_maturity uses adjusted_end"
        );
    }

    #[test]
    fn overnight_period_growth_handles_weekend_start_using_preceding_business_day() {
        // Saturday 2025-01-04 -> Monday 2025-01-06 (2 calendar days, Act/365F).
        // Flat log-linear forward curve with pseudo-DF = exp(-0.0365 * t) so every
        // 1-business-day step projects ~0.0365 simple daily rate; growth over 2 days
        // must be 2/365 * rate (NOT 3/365 and NOT failing on weekend fixing date).
        let base = date!(2025 - 01 - 02);
        let sat = date!(2025 - 01 - 04);
        let mon = date!(2025 - 01 - 06);
        let fwd = ForwardCurve::builder("GBP-SONIA-OIS")
            .base_date(base)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, 1.0 / 1.04)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("fwd");
        let growth = overnight_period_growth(&fwd, sat, mon, DayCount::Act365F, "gblo", None)
            .expect("weekend start must resolve preceding business day");
        // Preceding good business day is Friday 2025-01-03; 1-business-day span
        // [Fri, Mon) = 3 days at (1.04^(3/365) - 1) / (3/365). Over 2 days [Sat, Mon):
        // 2 * (1.04^(3/365) - 1) / 3 = 0.000214942660092513.
        let expected = 0.000_214_942_660_092_513;
        assert!(
            (growth - expected).abs() < 1e-12,
            "growth={growth}, expected={expected}"
        );
    }

    #[test]
    fn workout_exit_separates_intermediate_principal_and_call_premium_from_par_redemption() {
        use finstack_quant_cashflows::builder::AmortizationSpec;
        use finstack_quant_core::currency::Currency;
        use finstack_quant_core::dates::BusinessDayConvention;
        use finstack_quant_core::money::Money;

        let as_of = date!(2025 - 01 - 01);
        let mid = date!(2026 - 01 - 01);
        let exit = date!(2027 - 01 - 01);
        let maturity = date!(2028 - 01 - 01);
        let mut fixed = crate::bond::CashflowSpec::fixed(0.06, Tenor::annual(), DayCount::Act365F)
            .expect("spec");
        if let crate::bond::CashflowSpec::Fixed(spec) = &mut fixed {
            spec.schedule
                .update(|input| {
                    input.business_day_convention = BusinessDayConvention::Unadjusted;
                    input.stub = StubKind::None;
                    input.calendar_id = Some("weekends_only".into());
                })
                .expect("schedule");
        }
        let mut bond = Bond::builder()
            .id("ASW-WORKOUT-AMORT".into())
            .notional(Money::from((100_i64, Currency::USD)))
            .issue_date(as_of)
            .maturity(maturity)
            .cashflow_spec(crate::bond::CashflowSpec::amortizing(
                fixed,
                AmortizationSpec::LinearTo {
                    final_notional: Money::new(25.0, Currency::USD).expect("money"),
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
                std::num::NonZeroU32::MIN,
            ))
            .discount_curve_id("DISC".into())
            .build()
            .expect("bond");
        bond.settlement_convention = Some(crate::bond::BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days: 0,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: None,
        });
        bond.instrument_pricing_overrides
            .model_config
            .asw_forward_curve_id = Some("USD-SOFR-3M".into());
        bond.instrument_pricing_overrides.model_config.asw_index_id = Some("USD-SOFR-3M".into());
        let disc = DiscountCurve::builder("DISC")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, 0.96), (2.0, 0.92), (3.0, 0.88)])
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("disc");
        let fwd = ForwardCurve::builder("USD-SOFR-3M")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, 0.96), (2.0, 0.92), (3.0, 0.88)])
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("fwd");
        let market = MarketContext::new()
            .insert(disc)
            .expect("market")
            .insert(fwd)
            .expect("fwd");
        // Intermediate amort at 2026-01-01 = 25, coupon = 6 (total 31).
        // Workout exit at 2027-01-01 retires remaining par 75 + coupon 4.5 + call premium 2 = 81.5.
        let workout_flows = vec![
            (mid, Money::new(31.0, Currency::USD).expect("money")),
            (exit, Money::new(81.5, Currency::USD).expect("money")),
        ];
        let terms = build_asset_swap_terms(
            &bond,
            &market,
            as_of,
            as_of,
            None,
            None,
            Some((exit, &workout_flows)),
        )
        .expect("workout ASW terms");
        // Principal PV: 25 * 0.96 + 75 * 0.92 = 93.0.
        // Coupon/premium PV: 6 * 0.96 + (4.5 + 2.0) * 0.92 = 11.74.
        let expected_principal_pv = 93.0;
        let expected_coupon_pv = 11.74;
        assert!(
            (terms.principal_pv - expected_principal_pv).abs() < 1e-10,
            "principal_pv={}, expected={expected_principal_pv}",
            terms.principal_pv
        );
        assert!(
            (terms.coupon_pv - expected_coupon_pv).abs() < 1e-10,
            "coupon_pv={}, expected={expected_coupon_pv}",
            terms.coupon_pv
        );
    }
}
