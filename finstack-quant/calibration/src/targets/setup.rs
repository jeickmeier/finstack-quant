//! Calibration target construction and shared input validation.
//!
use crate::api::schema::FittedExpiryExtrapolation;
use crate::build::prepared::PreparedQuote;
use crate::config::ResidualWeightingScheme;
use crate::constants::{OrderedF64, TOLERANCE_DUP_KNOTS, WEIGHT_MIN_FLOOR};
use crate::quotes::MarketQuote;
use crate::quotes::RateQuote;
use crate::quotes::VolQuote;
use crate::solver::traits::TimeGridAndGuesses;
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::VolSurface;
#[cfg(test)]
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_models::rates::clock::model_time_on_curve;
use finstack_quant_valuations_core::market::conventions::ConventionRegistry;
use std::cell::RefCell;
use std::collections::BTreeMap;

#[derive(Debug)]
pub(crate) struct EquityForwardInputs {
    base_date: Date,
    spot: f64,
    continuous_yield: Option<f64>,
    cash_dividends: Vec<(f64, f64)>,
}

impl EquityForwardInputs {
    pub(crate) fn has_proportional_carry(&self) -> bool {
        self.continuous_yield.is_some()
    }

    pub(crate) fn forward(&self, discount: &dyn Discounting, expiry: f64) -> Result<f64> {
        let curve_time = |time| {
            model_time_on_curve(
                self.base_date,
                time,
                discount.base_date(),
                discount.day_count(),
            )
        };
        let discount_factor = discount.df_between_times(curve_time(0.0)?, curve_time(expiry)?)?;
        if !discount_factor.is_finite() || discount_factor <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "equity forward discount factor must be finite and positive at T={expiry}, got {discount_factor}"
            )));
        }
        let prepaid = if let Some(dividend_yield) = self.continuous_yield {
            self.spot * (-dividend_yield * expiry).exp()
        } else {
            let entitled = self
                .cash_dividends
                .iter()
                .filter(|(time, _)| *time <= expiry)
                .map(|(_, present_value)| -*present_value);
            finstack_quant_core::math::summation::neumaier_sum(
                std::iter::once(self.spot).chain(entitled),
            )?
        };
        let forward = prepaid / discount_factor;
        if !forward.is_finite() || forward <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "equity forward must be finite and positive at T={expiry}; spot={}, prepaid={prepaid}, df={discount_factor}",
                self.spot
            )));
        }
        Ok(forward)
    }
}

/// Keep the first authored optimizer observation for each strike. All original
/// IDs, including same-strike call/put companions, remain required replay rows.
pub(crate) fn optimizer_smile(points: &[(f64, f64)]) -> (Vec<f64>, Vec<f64>) {
    let mut strikes = std::collections::BTreeSet::new();
    points
        .iter()
        .copied()
        .filter(|(strike, _)| {
            strikes.insert(OrderedF64(if *strike == 0.0 { 0.0 } else { *strike }))
        })
        .unzip()
}

pub(crate) fn relative_vol_tolerance(absolute_tolerance: f64, quote_vols: &[f64]) -> Result<f64> {
    if !absolute_tolerance.is_finite() || absolute_tolerance <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "absolute volatility tolerance must be finite and positive".into(),
        ));
    }
    if quote_vols.is_empty() || quote_vols.iter().any(|vol| !vol.is_finite() || *vol <= 0.0) {
        return Err(finstack_quant_core::Error::Validation(
            "SABR relative tolerance requires finite positive volatility quotes".into(),
        ));
    }
    let max_quote = quote_vols.iter().copied().fold(0.0_f64, f64::max);
    Ok(absolute_tolerance / max_quote)
}

/// Filter market quotes down to equity option volatility quotes for `underlying_ticker`.
pub(crate) fn extract_equity_option_quotes<'a>(
    quotes: &'a [MarketQuote],
    underlying_ticker: &str,
) -> Result<Vec<&'a VolQuote>> {
    let option_quotes: Vec<&'a VolQuote> = quotes
        .iter()
        .filter_map(|quote| match quote {
            MarketQuote::Vol(vol_quote) => Some(vol_quote),
            _ => None,
        })
        .filter(|vol_quote| match vol_quote {
            VolQuote::OptionVol { underlying, .. } => underlying.as_str() == underlying_ticker,
            VolQuote::SwaptionVol { .. } | VolQuote::CapFloorVol { .. } => false,
        })
        .collect();
    if option_quotes.is_empty() {
        return Err(finstack_quant_core::Error::Input(
            finstack_quant_core::InputError::TooFewPoints,
        ));
    }
    Ok(option_quotes)
}

/// Price for one quoted unit of the exact security named in the calibration.
#[derive(Clone, Copy)]
pub(crate) struct EquitySpot {
    pub(crate) amount: f64,
    currency: Option<Currency>,
}

/// Resolve an equity spot price from an explicit override or a `MarketContext` price scalar.
pub(crate) fn resolve_equity_spot(
    spot_override: Option<f64>,
    underlying_ticker: &str,
    context: &MarketContext,
) -> Result<EquitySpot> {
    if let Some(amount) = spot_override {
        return Ok(EquitySpot {
            amount,
            currency: None,
        });
    }
    let scalar = context.get_price(underlying_ticker)?;
    if let Some(money) = scalar.get_price() {
        return Ok(EquitySpot {
            amount: money.amount(),
            currency: Some(money.currency()),
        });
    }
    scalar
        .get_unitless()
        .map(|amount| EquitySpot {
            amount,
            currency: None,
        })
        .ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "unsupported spot for '{underlying_ticker}'"
            ))
        })
}

pub(crate) fn resolve_continuous_dividend_yield(
    ticker: &str,
    dividend_yield_override: Option<f64>,
    context: &MarketContext,
    label: &str,
) -> Result<Option<f64>> {
    let continuous_yield = match dividend_yield_override {
        Some(value) => Some(value),
        None => {
            let scalar_key = format!("{ticker}-DIVYIELD");
            match context.get_price(&scalar_key) {
                Ok(scalar) => Some(scalar.get_unitless().ok_or_else(|| {
                    finstack_quant_core::Error::Validation(format!(
                        "equity carry scalar '{scalar_key}' must be unitless"
                    ))
                })?),
                Err(_) => None,
            }
        }
    };
    if let Some(value) = continuous_yield
        && !value.is_finite()
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{label} dividend yield must be finite, got {value}"
        )));
    }
    Ok(continuous_yield)
}

pub(crate) fn resolve_equity_forward_inputs(
    ticker: &str,
    base_date: Date,
    quote: EquitySpot,
    dividend_yield_override: Option<f64>,
    discount: &dyn Discounting,
    context: &MarketContext,
) -> Result<EquityForwardInputs> {
    let spot = quote.amount;
    if !spot.is_finite() || spot <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "equity spot must be finite and positive, got {spot}"
        )));
    }
    if let Some(value) =
        resolve_continuous_dividend_yield(ticker, dividend_yield_override, context, "equity")?
    {
        return Ok(EquityForwardInputs {
            base_date,
            spot,
            continuous_yield: Some(value),
            cash_dividends: Vec::new(),
        });
    }

    let mut schedules = context
        .dividends_iter()
        .filter(|(_, schedule)| schedule.get_underlying().as_str() == ticker);
    let (_, schedule) = schedules.next().ok_or_else(|| {
        finstack_quant_core::Error::Input(finstack_quant_core::InputError::NotFound {
            id: format!("explicit dividend yield or dividend schedule for equity '{ticker}'"),
        })
    })?;
    if schedules.next().is_some() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "multiple dividend schedules match equity '{ticker}'"
        )));
    }

    if schedule.get_share_basis() != ticker || quote.currency != Some(schedule.get_currency()) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "equity '{ticker}' requires cash distributions on its quoted share basis and in its spot currency"
        )));
    }
    let mut cash_dividends = Vec::new();
    for event in schedule.get_events() {
        if event.get_ex_date() <= base_date {
            continue;
        }
        if event.get_pay_date() < event.get_ex_date() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "equity '{ticker}' forward does not support payment before entitlement for dividend '{}'",
                event.get_event_id()
            )));
        }
        let ex_time = DayCount::Act365F.year_fraction(
            base_date,
            event.get_ex_date(),
            DayCountContext::default(),
        )?;
        let discount_factor = discount.df_between_dates(base_date, event.get_pay_date())?;
        let amount = event.get_amount().amount();
        let pv = amount * discount_factor;
        if !pv.is_finite() || (amount != 0.0 && pv <= 0.0) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "equity '{ticker}' dividend '{}' has an unrepresentable present value",
                event.get_event_id()
            )));
        }
        cash_dividends.push((ex_time, pv));
    }

    Ok(EquityForwardInputs {
        base_date,
        spot,
        continuous_yield: None,
        cash_dividends,
    })
}

/// Reprice the original option quotes through the published surface evaluator.
pub(crate) fn surface_quote_residuals(
    surface: &VolSurface,
    quotes: &[MarketQuote],
    underlying: &str,
    base_date: Date,
) -> Result<BTreeMap<String, f64>> {
    let mut residuals = BTreeMap::new();
    for quote in quotes {
        if let MarketQuote::Vol(VolQuote::OptionVol {
            id,
            underlying: ticker,
            expiry,
            strike,
            vol,
            ..
        }) = quote
        {
            if ticker.as_str() != underlying || *expiry <= base_date {
                continue;
            }
            let t =
                DayCount::Act365F.year_fraction(base_date, *expiry, DayCountContext::default())?;
            let fitted = finstack_quant_models::volatility::get_surface_vol(surface, t, *strike)?;
            residuals.insert(id.to_string(), fitted - vol);
        }
    }
    Ok(residuals)
}

/// Resolve the fixing benchmark that owns a rate instrument's accrued interest.
pub(crate) fn rate_quote_index(
    quote: &RateQuote,
) -> Result<&'static finstack_quant_valuations_core::market::conventions::RateIndexConventions> {
    ConventionRegistry::try_global()?.require_rate_index(rate_quote_index_id(quote)?)
}

/// Exact historical fixing identity, including exchange-selected futures benchmarks.
pub(crate) fn rate_quote_index_id(
    quote: &RateQuote,
) -> Result<&finstack_quant_core::types::IndexId> {
    Ok(match quote {
        RateQuote::Deposit { index, .. }
        | RateQuote::Fra { index, .. }
        | RateQuote::Swap { index, .. } => index,
        RateQuote::Futures { contract, .. } => {
            &ConventionRegistry::try_global()?
                .require_ir_future(contract)?
                .index_id
        }
    })
}

/// Check the benchmark cashflow currency before scaling raw residuals into scalar values.
pub(crate) fn validate_rate_currency(quote: &RateQuote, expected: Currency) -> Result<()> {
    let actual = rate_quote_index(quote)?.currency;
    if actual != expected {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Rate quote {} references {actual}, but this calibration requires {expected}",
            quote.id()
        )));
    }
    Ok(())
}

/// Resolve the day count convention for a discount or forward curve from market conventions.
pub(crate) fn curve_day_count_from_quotes(quotes: &[RateQuote]) -> Result<DayCount> {
    let mut curve_day_count: Option<DayCount> = None;

    for q in quotes {
        let idx_conv = rate_quote_index(q)?;
        match curve_day_count {
            Some(day_count) if day_count != idx_conv.day_count => {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Mixed rate index day counts for curve construction: got {:?} and {:?}",
                    day_count, idx_conv.day_count
                )));
            }
            Some(_) => {}
            None => curve_day_count = Some(idx_conv.day_count),
        }
    }

    curve_day_count.ok_or_else(|| {
        finstack_quant_core::Error::Validation(
            "Unable to resolve curve day count: no rate quotes provided".to_string(),
        )
    })
}

/// Closed-form proxy for a par instrument's fixed-leg annuity (PV01) at maturity
/// `t`, used by discount and forward residual weights to put residuals on a
/// common rate-error scale.
///
/// The continuously-discounted annuity of a unit-coupon par instrument is
/// `A(t, r) = (1 − e^{−r·t}) / r`, with the well-defined limit
/// `A → t` as `r → 0`. This is exact for a continuously-paid coupon and a tight
/// proxy for the discrete fixed-leg annuity `Σ τ_i·DF_i` of swaps; for a single-
/// period instrument (deposit / FRA) it reduces to `≈ t`, which is the correct
/// PV01 there. The proxy needs only the quote's own par rate, so it works inside
/// `residual_weights` where no calibrated curve is yet available.
pub(crate) fn quote_annuity_proxy(quote: &PreparedQuote<RateQuote>, t: f64) -> f64 {
    let r = quote.quote.implied_rate();
    // Use the absolute rate: a negative-rate regime (EUR/JPY) still has a
    // well-defined positive annuity, and `(1 − e^{−r·t})/r` is symmetric in the
    // sign of `r` only to second order — `|r|` keeps the proxy stable and positive.
    let r_abs = if r.is_finite() { r.abs() } else { 0.0 };
    let t_pos = t.max(1e-6);
    let annuity = if r_abs < 1e-8 {
        // r → 0 limit: A(t, 0) = t.
        t_pos
    } else {
        (1.0 - (-r_abs * t_pos).exp()) / r_abs
    };
    // Floor strictly positive so the `1/A²` weight is always finite.
    annuity.max(1e-6)
}

/// Reusable scratch context for calibration targets.
///
/// Holds a `RefCell<MarketContext>` that is mutated in place with the trial
/// curve before each residual evaluation, avoiding a full
/// `MarketContext::clone()` per call. Targets are constructed per step and never
/// shared across threads; the `RefCell` itself is `!Sync`, which prevents
/// accidental cross-thread reuse.
pub(crate) struct ContextScratch {
    scratch: RefCell<MarketContext>,
}

impl ContextScratch {
    /// Create a scratch seeded with `base_context`.
    pub(crate) fn new(base_context: MarketContext) -> Self {
        Self {
            scratch: RefCell::new(base_context),
        }
    }

    /// Run `op` against a `MarketContext` containing `curve` plus the base context's data.
    pub(crate) fn with_curve<C, F, T>(&self, curve: &C, op: F) -> Result<T>
    where
        C: Clone + Into<finstack_quant_core::market_data::context::CurveStorage>,
        F: FnOnce(&MarketContext) -> Result<T>,
    {
        self.with_curve_then(curve, |_| Ok(()), op)
    }

    /// Like [`Self::with_curve`], but runs `after_insert` on the scratch context
    /// once the trial curve is in place — used to sync derived market objects
    /// (e.g. a credit index holding its own copy of the curve) before pricing.
    pub(crate) fn with_curve_then<C, S, F, T>(&self, curve: &C, after_insert: S, op: F) -> Result<T>
    where
        C: Clone + Into<finstack_quant_core::market_data::context::CurveStorage>,
        S: FnOnce(&mut MarketContext) -> Result<()>,
        F: FnOnce(&MarketContext) -> Result<T>,
    {
        // `insert_mut` keeps the existing storage intact and only overwrites the
        // single curve entry, so a panic mid-insert cannot leave an empty context
        // behind for subsequent calls.
        let mut ctx = self.scratch.borrow_mut();
        ctx.insert_mut(curve.clone())?;
        after_insert(&mut ctx)?;
        op(&ctx)
    }
}

/// Least-squares weight for a par rate-instrument residual at pillar `t`.
///
/// The residual handed to the global solver is `pv / residual_notional`. For a
/// par instrument `PV(r) ≈ A(t)·(r − r_par)·notional`, so the residual is
/// `≈ A(t)·Δr` — a PV01-scaled rate error. The solver minimises
/// `Σ (r_i·√w_i)²`, so recovering a common rate-error scale needs
/// `w_i ≈ 1/A(t)²`; the scheme factor then applies the relative time emphasis
/// the user selected on top of that scale.
///
/// # Arguments
///
/// * `quote` - Prepared quote whose par rate feeds the annuity proxy.
/// * `t` - Pillar time in years (positive).
/// * `scheme` - Weighting scheme selected for the curve family being solved.
pub(crate) fn pv01_residual_weight(
    quote: &PreparedQuote<RateQuote>,
    t: f64,
    scheme: &ResidualWeightingScheme,
) -> f64 {
    let annuity = quote_annuity_proxy(quote, t);
    let weight = 1.0 / (annuity * annuity) * scheme_factor(scheme, t);
    if weight.is_finite() {
        weight.max(WEIGHT_MIN_FLOOR)
    } else {
        WEIGHT_MIN_FLOOR
    }
}

/// Relative time emphasis applied by a residual weighting scheme at pillar `t`.
///
/// # Arguments
///
/// * `scheme` - Weighting scheme selected for the curve family being solved.
/// * `t` - Pillar time in years (positive).
pub(crate) fn scheme_factor(scheme: &ResidualWeightingScheme, t: f64) -> f64 {
    match scheme {
        ResidualWeightingScheme::Equal => 1.0,
        ResidualWeightingScheme::LinearTime => t,
        ResidualWeightingScheme::SqrtTime => t.sqrt(),
        ResidualWeightingScheme::InverseDuration => 1.0 / t.max(0.1),
    }
}

/// Sort `(time, initial_guess, quote)` entries by time and split them into the
/// strictly increasing knot grid the global solver requires.
///
/// # Arguments
///
/// * `entries` - Unordered `(pillar time, initial parameter guess, quote)` triples.
/// * `label` - Curve family name used in the duplicate-knot error message.
///
/// # Errors
///
/// Returns `Error::Calibration` when two entries fall within
/// [`TOLERANCE_DUP_KNOTS`] of each other.
pub(crate) fn sorted_knot_grid<Q>(
    mut entries: Vec<(f64, f64, Q)>,
    label: &str,
) -> Result<TimeGridAndGuesses<Q>> {
    entries.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut times: Vec<f64> = Vec::with_capacity(entries.len());
    let mut initials = Vec::with_capacity(entries.len());
    let mut active_quotes = Vec::with_capacity(entries.len());
    for (t, guess, quote) in entries {
        if let Some(&prev) = times.last()
            && (t - prev).abs() <= TOLERANCE_DUP_KNOTS
        {
            return Err(finstack_quant_core::Error::Calibration {
                message: format!(
                    "Duplicate or unsorted {label} knot times detected (prev={prev:.10}, new={t:.10}). \
Ensure quotes map to strictly increasing year fractions."
                ),
                category: "global_solve".to_string(),
            });
        }
        times.push(t);
        initials.push(guess);
        active_quotes.push(quote);
    }
    Ok(TimeGridAndGuesses {
        times,
        initials,
        quotes: active_quotes,
    })
}

/// Interpolate implied volatility in expiry by linear interpolation of total
/// variance `w = σ²T` at a fixed absolute strike (Gatheral).
///
/// Each neighbouring slice is evaluated by `total_variance` in its own
/// forward-moneyness coordinate, so the interpolated `w` refers to the same
/// absolute strike across `T₁`, `T`, and `T₂`. Extrapolation holds the nearest
/// slice's total variance (`FlatTotalVariance`) or rejects the target (`Error`).
///
/// # Arguments
///
/// * `label` - Model name used in error messages (e.g. `"SABR"`, `"SVI"`).
/// * `target_expiry` - Target expiry in years; must be positive.
/// * `target_strike` - Absolute strike the grid cell is evaluated at.
/// * `slices` - Calibrated per-expiry slice parameters keyed by expiry.
/// * `total_variance` - `(slice_expiry, slice_params) -> w` evaluator; must
///   return a finite, non-negative total variance at `target_strike`.
/// * `extrapolation` - Policy applied when `target_expiry` lies outside the
///   calibrated expiry range.
///
/// # Errors
///
/// Returns `Error::Validation` for a non-positive target expiry, an
/// out-of-range target under `Error`, or an invalid interpolated variance, and
/// `Error::Calibration` when `slices` is empty.
pub(crate) fn interpolate_total_variance<S>(
    label: &str,
    target_expiry: f64,
    target_strike: f64,
    slices: &BTreeMap<OrderedF64, S>,
    total_variance: impl Fn(f64, &S) -> Result<f64>,
    extrapolation: FittedExpiryExtrapolation,
) -> Result<f64> {
    if target_expiry <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{label} interpolation target expiry must be positive; got {target_expiry:.6}"
        )));
    }

    let (Some((&min_key, _)), Some((&max_key, _))) =
        (slices.iter().next(), slices.iter().next_back())
    else {
        return Err(finstack_quant_core::Error::Calibration {
            message: format!("No calibrated {label} parameters"),
            category: "vol_surface".to_string(),
        });
    };
    let min_t = min_key.into_inner();
    let max_t = max_key.into_inner();

    if extrapolation == FittedExpiryExtrapolation::Error
        && (target_expiry < min_t || target_expiry > max_t)
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Target expiry t={target_expiry:.6} is out of bounds for calibrated expiries \
[{min_t:.6}, {max_t:.6}]. Set params.expiry_extrapolation='flat_total_variance' to allow flat \
total-variance extrapolation."
        )));
    }

    let mut before = None;
    let mut after = None;
    for (&kt, p) in slices {
        let kt_f = kt.into_inner();
        if kt_f <= target_expiry {
            before = Some((kt_f, p));
        }
        if kt_f >= target_expiry && after.is_none() {
            after = Some((kt_f, p));
        }
    }

    let w = match (before, after) {
        (Some((t1, p1)), Some((t2, p2))) if (t2 - t1).abs() > 1e-12 => {
            let w1 = total_variance(t1, p1)?;
            let w2 = total_variance(t2, p2)?;
            let tau = ((target_expiry - t1) / (t2 - t1)).clamp(0.0, 1.0);
            w1 + tau * (w2 - w1)
        }
        (Some((t, p)), _) | (_, Some((t, p))) => total_variance(t, p)?,
        (None, None) => {
            return Err(finstack_quant_core::Error::Calibration {
                message: format!("No {label} expiry neighbours for target t={target_expiry:.6}"),
                category: "vol_surface".to_string(),
            });
        }
    };
    if !w.is_finite() || w < 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{label} total-variance interpolation produced invalid w={w:.6} at \
T={target_expiry:.6}, K={target_strike:.4}"
        )));
    }
    Ok((w / target_expiry).sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::dividends::{DividendEvent, DividendSchedule};
    use finstack_quant_core::money::Money;
    use time::macros::date;

    fn discount_curve() -> DiscountCurve {
        DiscountCurve::builder("USD-OIS")
            .base_date(date!(2025 - 01 - 01))
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (2.0, 0.9417645335842487)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve")
    }

    #[test]
    fn missing_equity_carry_is_rejected() {
        let discount = discount_curve();
        let error = resolve_equity_forward_inputs(
            "SPX",
            date!(2025 - 01 - 01),
            EquitySpot {
                amount: 100.0,
                currency: Some(Currency::USD),
            },
            None,
            &discount,
            &MarketContext::new(),
        )
        .expect_err("missing carry");
        assert!(error.to_string().contains("dividend"));
    }

    #[test]
    fn relative_vol_tolerance_enforces_the_absolute_budget_at_the_largest_quote() {
        let relative = relative_vol_tolerance(0.001, &[0.10, 0.40]).expect("valid quote budget");
        // CALIBRATION-TARGETS-011: the 0.40 quote limits relative error to 0.25%.
        assert!((relative - 0.0025).abs() <= 1e-15);
    }

    #[test]
    fn relative_vol_tolerance_rejects_zero_quotes() {
        let error = relative_vol_tolerance(0.001, &[0.0, 0.0])
            .expect_err("SABR requires positive volatility quotes");
        assert!(
            error
                .to_string()
                .contains("finite positive volatility quotes")
        );
    }

    #[test]
    fn equity_forward_is_invariant_to_curve_clock_and_base() {
        let base = date!(2025 - 01 - 01);
        let surface_base = date!(2025 - 04 - 01);
        let ex_date = date!(2025 - 07 - 01);
        let schedule = DividendSchedule::new(
            "SPX-DIVS",
            "SPX",
            "SPX",
            Currency::USD,
            vec![
                DividendEvent::new(
                    "distribution-1",
                    ex_date,
                    ex_date,
                    Money::from((5_i64, Currency::USD)),
                )
                .unwrap(),
            ],
        )
        .expect("dividends");
        let context = MarketContext::new().insert_dividends(schedule);
        // Forward on Apr 1 2026, net of USD 5 paid 91 days into the
        // one-year contract. Both clocks represent continuous 5% ACT/365F.
        let expected = 99.93587187312225;
        for (day_count, curve_base, knot) in [
            (
                DayCount::Act365F,
                base,
                (1.2465753424657535, 0.9395739349875519),
            ),
            (DayCount::Act365F, surface_base, (1., 0.951229424500714)),
            (
                DayCount::Act360,
                base,
                (1.2638888888888888, 0.9395739349875519),
            ),
            (
                DayCount::Act360,
                surface_base,
                (1.0138888888888888, 0.951229424500714),
            ),
        ] {
            let curve = DiscountCurve::builder("USD")
                .base_date(curve_base)
                .day_count(day_count)
                .knots([(0.0, 1.0), knot])
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("curve");
            let inputs = resolve_equity_forward_inputs(
                "SPX",
                surface_base,
                EquitySpot {
                    amount: 100.0,
                    currency: Some(Currency::USD),
                },
                None,
                &curve,
                &context,
            )
            .expect("carry");
            assert!(!inputs.has_proportional_carry());
            assert!((inputs.forward(&curve, 1.0).expect("forward") - expected).abs() < 1e-10);
            let continuous = resolve_equity_forward_inputs(
                "SPX",
                surface_base,
                EquitySpot {
                    amount: 100.0,
                    currency: Some(Currency::USD),
                },
                Some(0.02),
                &curve,
                &context,
            )
            .expect("yield");
            assert!(continuous.has_proportional_carry());
            assert!(
                (continuous.forward(&curve, 1.0).expect("forward") - 103.0454533953517).abs()
                    < 1e-10
            );
        }
    }

    #[test]
    fn market_13_new_holder_excludes_ex_past_cash_and_discounts_each_entitled_payment() {
        let base = date!(2025 - 01 - 01);
        let ex_date = date!(2025 - 06 - 01);
        let first = date!(2026 - 01 - 01);
        let last = date!(2027 - 01 - 01);
        let curve = DiscountCurve::builder("USD")
            .base_date(base)
            .day_count(DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Error)
            .knots([(0.0, 1.0), (1.0, 0.75), (2.0, 0.5)])
            .build()
            .unwrap();
        let spot = EquitySpot {
            amount: 100.0,
            currency: Some(Currency::USD),
        };
        let event = |id: &str, ex, pay, amount: i64| {
            DividendEvent::new(id, ex, pay, Money::from((amount, Currency::USD))).unwrap()
        };
        let market = |events| {
            MarketContext::new().insert_dividends(
                DividendSchedule::new("EQ-CASH", "EQ", "EQ", Currency::USD, events).unwrap(),
            )
        };
        let source = market(vec![
            event("prior", date!(2024 - 12 - 30), first, 40),
            event("today", base, first, 30),
            event("A", ex_date, first, 4),
            event("B", ex_date, last, 2),
        ]);
        let inputs =
            resolve_equity_forward_inputs("EQ", base, spot, None, &curve, &source).unwrap();
        // A and B are the only claims acquired after the base-date ex event.
        // Their present values are USD 3 and USD 1. The prepaid spot is USD 96.
        assert!((inputs.forward(&curve, 1.0).unwrap() - 128.0).abs() < 1e-12);
        let special = market(vec![event("special", ex_date, date!(2025 - 05 - 01), 4)]);
        let err =
            resolve_equity_forward_inputs("EQ", base, spot, None, &curve, &special).unwrap_err();
        assert!(err.to_string().contains("payment before entitlement"));
    }

    #[test]
    fn entitled_dividend_uses_payment_discount_and_spot_currency() {
        let base = date!(2025 - 01 - 01);
        let ex_date = date!(2025 - 04 - 01);
        let pay_date = date!(2025 - 07 - 01);
        let expiry = 0.3287671232876712; // May 1
        let curve = DiscountCurve::builder("USD")
            .base_date(base)
            .day_count(DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Error)
            .day_count(DayCount::Act365F)
            .knots([
                (0.0, 1.0),
                (0.2465753424657534, 0.99),
                (0.4958904109589041, 0.98),
            ])
            .build()
            .unwrap();
        let spot = EquitySpot {
            amount: 100.0,
            currency: Some(Currency::USD),
        };
        let context = |ccy, amount| {
            let event =
                DividendEvent::new("Q1", ex_date, pay_date, Money::new(amount, ccy).unwrap())
                    .unwrap();
            MarketContext::new().insert_dividends(
                DividendSchedule::new("EQ-DIV", "EQ", "EQ", ccy, vec![event]).unwrap(),
            )
        };
        assert!(
            resolve_equity_forward_inputs(
                "EQ",
                base,
                spot,
                None,
                &curve,
                &context(Currency::JPY, 10.0)
            )
            .is_err()
        );
        let usd = context(Currency::USD, 10.0);
        let inputs = resolve_equity_forward_inputs("EQ", base, spot, None, &curve, &usd).unwrap();
        // USD 90.20 prepaid, May 1 factor log-interpolated on Apr/Jul knots.
        assert!((inputs.forward(&curve, expiry).expect("forward") - 91.416565018916).abs() < 1e-10);

        let flat = DiscountCurve::builder("FLAT")
            .base_date(base)
            .day_count(DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Error)
            .knots([(0.0, 1.0), (1.0, 1.0)])
            .build()
            .unwrap();
        let converted = context(Currency::USD, 0.10);
        let inputs =
            resolve_equity_forward_inputs("EQ", base, spot, None, &flat, &converted).unwrap();
        assert!((inputs.forward(&flat, expiry).unwrap() - 99.90).abs() < 1e-10);
    }

    #[test]
    fn cash_dividend_schedule_drives_prepaid_forward() {
        let discount = discount_curve();
        let ex_date = date!(2025 - 07 - 01);
        let schedule = DividendSchedule::new(
            "SPX-DIVS",
            "SPX",
            "SPX",
            Currency::USD,
            vec![
                DividendEvent::new(
                    "distribution-1",
                    ex_date,
                    ex_date,
                    Money::from((5_i64, Currency::USD)),
                )
                .unwrap(),
            ],
        )
        .expect("dividend schedule");
        let context = MarketContext::new().insert_dividends(schedule);
        let inputs = resolve_equity_forward_inputs(
            "SPX",
            date!(2025 - 01 - 01),
            EquitySpot {
                amount: 100.0,
                currency: Some(Currency::USD),
            },
            None,
            &discount,
            &context,
        )
        .expect("schedule carry");

        // Flat continuous 3%, USD 5 paid July 1 (181 days).
        let expected = 97.96926227906873;
        let actual = inputs.forward(&discount, 1.0).expect("forward");
        assert!((actual - expected).abs() < 1e-12);
    }
}
