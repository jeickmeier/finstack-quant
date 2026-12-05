//! Calibration target construction and shared input validation.
//!
use crate::api::schema::FittedExpiryExtrapolation;
use crate::build::context::BuildCtx;
use crate::build::prepared::PreparedQuote;
use crate::config::ResidualWeightingScheme;
use crate::constants::{OrderedF64, TOLERANCE_DUP_KNOTS, WEIGHT_MIN_FLOOR};
use crate::quotes::RateQuote;
use crate::quotes::VolQuote;
use crate::quotes::{ExtractQuotes, MarketQuote};
use crate::solver::traits::TimeGridAndGuesses;
use finstack_quant_cashflows::builder::FloatingLegCompounding;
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

/// Check the `(times, params)` pair handed to a global-solve curve build:
/// equal lengths and strictly increasing, strictly positive knot times.
///
/// `label` names the curve kind in the error message (`""`, `"hazard "`,
/// `"inflation "`).
pub(crate) fn validate_global_knot_grid(times: &[f64], params: &[f64], label: &str) -> Result<()> {
    if times.len() != params.len() {
        return Err(finstack_quant_core::Error::Calibration {
            message: format!(
                "Global solve dimension mismatch: {} times vs {} params",
                times.len(),
                params.len()
            ),
            category: "global_solve".to_string(),
        });
    }
    let mut last_t = 0.0;
    for &t in times {
        if t <= last_t {
            return Err(finstack_quant_core::Error::Calibration {
                message: format!(
                    "Non-increasing {label}knot time {t:.10} detected (previous {last_t:.10}). \
Global solve requires strictly increasing times."
                ),
                category: "global_solve".to_string(),
            });
        }
        last_t = t;
    }
    Ok(())
}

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
            let dividend_pv: f64 = self
                .cash_dividends
                .iter()
                .filter(|(time, _)| *time <= expiry)
                .map(|(_, present_value)| *present_value)
                .sum();
            self.spot - dividend_pv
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
        cash_dividends.push((ex_time, event.get_amount().amount() * discount_factor));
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

/// Result of preparing rate quotes for a calibration target.
pub(crate) struct PreparedRateQuotes {
    /// Prepared quotes ready for the solver.
    pub(crate) quotes: Vec<PreparedQuote<RateQuote>>,
    /// Day count convention used for curve time-axis.
    pub(crate) curve_day_count: DayCount,
}

/// Common preflight for rates calibration targets: extract `RateQuote`s, resolve day count,
/// build a `BuildCtx`, and convert each quote into a [`PreparedQuote`].
///
/// Pass `curve_ids` as the role -> id mapping the underlying instruments expect (typically
/// "discount" and, for projection-aware quotes, "forward"). Pass `explicit_curve_day_count = None`
/// to derive the curve time-axis day count from the quote indices.
/// `ois_compounding_override` threads a step-level OIS compounding selection through
/// `BuildCtx`; pass `None` to use the index conventions.
pub(crate) fn prepare_rate_calibration_quotes(
    quotes: &[MarketQuote],
    base_date: Date,
    curve_ids: finstack_quant_core::FxHashMap<String, String>,
    explicit_curve_day_count: Option<DayCount>,
    residual_notional: f64,
    ois_compounding_override: Option<FloatingLegCompounding>,
) -> Result<PreparedRateQuotes> {
    let rates_quotes: Vec<RateQuote> = quotes.extract_quotes();
    if rates_quotes.is_empty() {
        return Err(finstack_quant_core::Error::Input(
            finstack_quant_core::InputError::TooFewPoints,
        ));
    }

    let curve_day_count = match explicit_curve_day_count {
        Some(day_count) => day_count,
        None => curve_day_count_from_quotes(&rates_quotes)?,
    };

    let build_ctx = BuildCtx::new(base_date, residual_notional, curve_ids)
        .with_ois_compounding_override(ois_compounding_override);

    let mut prepared = Vec::with_capacity(rates_quotes.len());
    for q in rates_quotes {
        let pq =
            crate::build::prepared::prepare_rate_quote(q, &build_ctx, curve_day_count, base_date)?;
        prepared.push(pq);
    }

    Ok(PreparedRateQuotes {
        quotes: prepared,
        curve_day_count,
    })
}

/// Convenience: `{ "discount" => discount_id, "forward" => forward_id }` curve-ids map.
pub(crate) fn discount_and_forward_curve_ids(
    discount_id: &str,
    forward_id: &str,
) -> finstack_quant_core::FxHashMap<String, String> {
    let mut m = finstack_quant_core::FxHashMap::default();
    m.insert("discount".to_string(), discount_id.to_string());
    m.insert("forward".to_string(), forward_id.to_string());
    m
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
            .knots([(0.0, 1.0), (2.0, (-0.06_f64).exp())])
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
    fn equity_forward_is_invariant_to_curve_clock_and_base() {
        let base = date!(2025 - 01 - 01);
        let surface_base = date!(2025 - 04 - 01);
        let expiry = date!(2026 - 04 - 01);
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
        let expected = (100.0
            - 5.0 * (-0.05 * (ex_date - surface_base).whole_days() as f64 / 365.0).exp())
            * (0.05_f64).exp();
        for (day_count, denominator) in [(DayCount::Act365F, 365.0), (DayCount::Act360, 360.0)] {
            for curve_base in [base, surface_base] {
                let days = (expiry - curve_base).whole_days() as f64;
                let curve = DiscountCurve::builder("USD")
                    .base_date(curve_base)
                    .day_count(day_count)
                    .knots([
                        (0.0, 1.0),
                        (days / denominator, (-0.05 * days / 365.0).exp()),
                    ])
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
                    (continuous.forward(&curve, 1.0).expect("forward") - 100.0 * (0.03_f64).exp())
                        .abs()
                        < 1e-10
                );
            }
        }
    }

    #[test]
    fn entitled_dividend_uses_payment_discount_and_spot_currency() {
        let base = date!(2025 - 01 - 01);
        let ex_date = date!(2025 - 04 - 01);
        let pay_date = date!(2025 - 07 - 01);
        let expiry = date!(2025 - 05 - 01);
        let years = |day: Date| (day - base).whole_days() as f64 / 365.0;
        let curve = DiscountCurve::builder("USD")
            .base_date(base)
            .day_count(DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Error)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (years(ex_date), 0.99), (years(pay_date), 0.98)])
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
        let prepaid = inputs.forward(&curve, years(expiry)).unwrap()
            * curve.df_between_dates(base, expiry).unwrap();
        assert!((prepaid - 90.20).abs() < 1e-10);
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
        assert!((inputs.forward(&flat, years(expiry)).unwrap() - 99.90).abs() < 1e-10);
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

        let event_time = DayCount::Act365F
            .year_fraction(date!(2025 - 01 - 01), ex_date, DayCountContext::default())
            .expect("event time");
        let expected = (100.0 - 5.0 * discount.df(event_time).expect("valid"))
            / discount.df(1.0).expect("valid");
        let actual = inputs.forward(&discount, 1.0).expect("forward");
        assert!((actual - expected).abs() < 1e-12);
    }
}
