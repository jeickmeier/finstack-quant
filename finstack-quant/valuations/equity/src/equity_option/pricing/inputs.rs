//! Equity-option market inputs, lifecycle, and discrete-dividend helpers.

use crate::equity_option::types::EquityOption;
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCountContext, DayCountContextState, VolatilityClock};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{VolQuoteType, VolSurface, VolSurfaceAxis};
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_models::types::ExerciseStyle;
use finstack_quant_models::types::{OptionMarketParams, OptionType};
use finstack_quant_models::volatility::{VolBoundary, VolPoint, VolSource, VolatilityConvention};
use finstack_quant_valuations_core::instruments::SettlementType;
use finstack_quant_valuations_core::instruments::pricing::volatility::validate_sigma;
use finstack_quant_valuations_core::pricer::{ModelKey, PricingError, PricingErrorContext};

pub(crate) fn require_european(inst: &EquityOption, model: &str) -> Result<()> {
    if !matches!(inst.exercise_style, ExerciseStyle::European) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{model} supports European EquityOption exercise only; got {:?}",
            inst.exercise_style
        )));
    }
    Ok(())
}
/// Resolve a fixed exercise/expiry state before running a live option model.
///
/// Returns `None` while the option is live. From an observed exercise date
/// onward it returns the remaining cash-settlement or physical-delivery value.
/// At or after expiry, a missing observation is an error rather than an
/// implicit auto-exercise assumption.
pub(crate) fn resolve_lifecycle_value(
    inst: &EquityOption,
    market: &MarketContext,
    as_of: Date,
) -> Result<Option<Money>> {
    let Some(exercise) = inst.exercise else {
        if as_of >= inst.expiry {
            return Err(finstack_quant_core::Error::Validation(format!(
                "EquityOption '{}' requires an exercise/expiry observation from expiry {} onward",
                inst.id, inst.expiry
            )));
        }
        return Ok(None);
    };

    if as_of < exercise.date {
        return Ok(None);
    }
    let currency = inst.currency;
    if !exercise.exercised {
        return Ok(Some(Money::from((0_i64, currency))));
    }
    if as_of > exercise.settlement_date {
        if !exercise.discharged {
            return Err(finstack_quant_core::Error::Validation(format!(
                "EquityOption '{}' exercised settlement {} is past due on {as_of} without discharge proof (set exercise.discharged = true)",
                inst.id, exercise.settlement_date
            )));
        }
        return Ok(Some(Money::from((0_i64, currency))));
    }

    let discount_curve = market.get_discount(inst.discount_curve_id.as_str())?;
    let settlement_df = discount_curve.df_between_dates(as_of, exercise.settlement_date)?;
    let unit_value = match inst.settlement {
        SettlementType::Cash => {
            let intrinsic = match inst.option_type {
                OptionType::Call => exercise.spot - inst.strike,
                OptionType::Put => inst.strike - exercise.spot,
            };
            if intrinsic < 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "EquityOption '{}' records an exercised cash settlement with negative intrinsic ({intrinsic}) on {}",
                    inst.id, exercise.date
                )));
            }
            intrinsic * settlement_df
        }
        SettlementType::Physical => {
            let spot = finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
                market.get_price(&inst.spot_id)?,
                currency,
            )?;
            let t = inst.day_count.year_fraction(
                as_of,
                exercise.settlement_date,
                DayCountContext::default(),
            )?;
            let future_dividends = inst
                .discrete_dividends
                .iter()
                .filter(|event| {
                    event.get_ex_date() > as_of && event.get_ex_date() <= exercise.settlement_date
                })
                .collect::<Vec<_>>();
            let q = finstack_quant_valuations_core::instruments::pricing::market_inputs::resolve_optional_dividend_yield(
                market,
                inst.div_yield_id.as_ref(),
            )?;
            let mut dividend_pv = finstack_quant_core::math::summation::NeumaierAccumulator::new();
            for event in future_dividends {
                dividend_pv.add(
                    event.get_amount().amount()
                        * discount_curve.df_between_dates(as_of, event.get_pay_date())?,
                )?;
            }
            let prepaid_forward = spot * (-q * t).exp() - dividend_pv.get_total()?;
            if !prepaid_forward.is_finite() || prepaid_forward < 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "EquityOption '{}' physical delivery prepaid forward must be finite and non-negative, got {prepaid_forward}",
                    inst.id
                )));
            }
            match inst.option_type {
                OptionType::Call => prepaid_forward - inst.strike * settlement_df,
                OptionType::Put => inst.strike * settlement_df - prepaid_forward,
            }
        }
    };

    Ok(Some(Money::from_model_value(
        unit_value * inst.quantity,
        currency,
    )?))
}

/// Market state an equity-option model pricer works from.
pub(crate) enum ModelInputs {
    /// The value is already fixed: an observed exercise/expiry. Total trade value in `inst.currency`.
    Settled(Money),
    /// Live option inputs for the model.
    Live(EquityOptionInputs),
}

/// Model failure tagged with the instrument and `model`.
pub(crate) fn model_error(
    inst: &EquityOption,
    model: ModelKey,
    error: impl std::fmt::Display,
) -> PricingError {
    PricingError::model_failure_with_context(
        error.to_string(),
        PricingErrorContext::from_instrument(inst).model(model),
    )
}

/// Shared pre-amble of the equity-option model pricers.
///
/// Resolves a fixed lifecycle value first, then runs the model's exercise and
/// dividend checks (`validate`) and collects live inputs with positive model time.
///
/// # Errors
///
/// Lifecycle and input-collection failures are model failures tagged with
/// `model`; `validate` errors are returned unchanged.
pub(crate) fn model_inputs(
    inst: &EquityOption,
    market: &MarketContext,
    as_of: Date,
    model: ModelKey,
    validate: impl FnOnce() -> std::result::Result<(), PricingError>,
) -> std::result::Result<ModelInputs, PricingError> {
    model_inputs_with(inst, market, as_of, model, true, validate)
}

fn model_inputs_with(
    inst: &EquityOption,
    market: &MarketContext,
    as_of: Date,
    model: ModelKey,
    require_vol_surface: bool,
    validate: impl FnOnce() -> std::result::Result<(), PricingError>,
) -> std::result::Result<ModelInputs, PricingError> {
    if let Some(pv) =
        resolve_lifecycle_value(inst, market, as_of).map_err(|e| model_error(inst, model, e))?
    {
        return Ok(ModelInputs::Settled(pv));
    }
    validate()?;
    let inputs = if require_vol_surface {
        collect_inputs(inst, market, as_of)
    } else {
        collect_base_inputs_detailed(inst, market, as_of).map(|(inputs, _, _, _, _)| inputs)
    }
    .map_err(|e| model_error(inst, model, e))?;
    Ok(ModelInputs::Live(inputs))
}

/// [`model_inputs`] for the European stochastic-volatility models (Heston,
/// rough Heston, rough Bergomi): rejects non-European exercise and future
/// discrete dividends, whose escrowed-dividend treatment is Black-Scholes-only.
/// Collects spot and carry without a Black quote. Rough Bergomi qualifies
/// its forward-variance strip separately when no flat override is supplied.
///
/// # Errors
///
/// As [`model_inputs`], plus a model failure for American/Bermudan exercise or
/// a dividend in `(as_of, expiry]`.
pub(crate) fn stochastic_vol_inputs(
    inst: &EquityOption,
    market: &MarketContext,
    as_of: Date,
    model: ModelKey,
    model_name: &str,
) -> std::result::Result<ModelInputs, PricingError> {
    model_inputs_with(inst, market, as_of, model, false, || {
        require_european(inst, model_name).map_err(|e| model_error(inst, model, e))?;
        reject_future_discrete_dividends_for_stochastic_vol(inst, as_of, model, model_name)
    })
}

/// Collected market inputs for equity option pricing.
///
/// The effective rate `r` reproduces the curve-native date-to-date discount
/// factor when applied over the configured model time `t_vol`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct EquityOptionInputs {
    /// Spot price of the underlying
    pub(crate) spot: f64,
    /// Effective risk-free rate consistent with `t_vol`
    pub(crate) r: f64,
    /// Dividend yield
    pub(crate) q: f64,
    /// Implied volatility in model-clock units.
    pub(crate) sigma: f64,
    /// Change in model volatility per unit change in the active quoted volatility.
    pub(crate) quote_to_model_scale: f64,
    /// Time to expiry for vol calculations (instrument day count; ACT/365F by default)
    pub(crate) t_vol: f64,
    /// Contractual cash payment date (`inst.payment_date.unwrap_or(inst.expiry)`).
    pub(crate) payment_date: Date,
    /// Discount factor `D(as_of, payment_date)` for cash payoff settlement.
    pub(crate) payment_df: f64,
    /// Exact ratio `D(as_of, payment_date) / D(as_of, expiry)` (`1.0` when `payment_date == expiry`).
    pub(crate) payment_scale: f64,
}

impl EquityOptionInputs {
    /// Ratio converting an expiry-discounted European payoff into payment-date PV: `D(V,P) / D(V,E)`.
    pub(crate) fn payment_scale(&self) -> f64 {
        self.payment_scale
    }
}

/// Discrete dividends that affect a live option: ex-date strictly after
/// `as_of` and on or before `inst.expiry`.
pub(crate) fn future_discrete_dividends(
    inst: &EquityOption,
    as_of: Date,
) -> impl Iterator<Item = &finstack_quant_core::market_data::dividends::DividendEvent> {
    inst.discrete_dividends
        .iter()
        .filter(move |event| event.get_ex_date() > as_of && event.get_ex_date() <= inst.expiry)
}

/// Whether any discrete dividend falls in `(as_of, expiry]`.
pub(crate) fn has_future_discrete_dividends(inst: &EquityOption, as_of: Date) -> bool {
    future_discrete_dividends(inst, as_of).next().is_some()
}

pub(crate) fn reject_future_discrete_dividends_for_stochastic_vol(
    inst: &EquityOption,
    as_of: Date,
    model: ModelKey,
    model_name: &str,
) -> std::result::Result<(), PricingError> {
    if has_future_discrete_dividends(inst, as_of) {
        return Err(PricingError::model_failure_with_context(
            format!(
                "{model_name} pricing does not support discrete dividends: the \
                 escrowed-dividend spot adjustment is a Black-Scholes-only construct \
                 and is invalid under stochastic volatility. Use the Black-Scholes \
                 pricer for discrete dividends, or supply a continuous dividend yield \
                 instead."
            ),
            PricingErrorContext::from_instrument(inst).model(model),
        ));
    }
    Ok(())
}

/// Future discrete dividends as `(time_to_ex_date, present_value)` pairs.
///
/// Only dividends in `(as_of, expiry]` with a positive model time are kept.
/// Times use the configured model day count (ACT/365F by default); each
/// amount is discounted with its own ex-date discount factor. The result
/// drives the escrowed-dividend spot adjustment and its rho correction.
pub(crate) fn future_dividends(
    inst: &EquityOption,
    disc_curve: &finstack_quant_core::market_data::term_structures::DiscountCurve,
    as_of: Date,
) -> Result<Vec<(f64, f64)>> {
    let divs = future_discrete_dividends(inst, as_of)
        .map(|event| {
            let t_div = inst.day_count.year_fraction(
                as_of,
                event.get_ex_date(),
                DayCountContext::default(),
            )?;
            let df = disc_curve.df_between_dates(as_of, event.get_pay_date())?;
            Ok((t_div, event.get_amount().amount() * df))
        })
        .collect::<finstack_quant_core::Result<Vec<_>>>()?
        .into_iter()
        .filter(|(t_div, _)| *t_div > 0.0)
        .collect();
    Ok(divs)
}

/// Collect inputs with curve-native discounting and the configured model time.
///
/// The curve's day count is consumed by its date-to-date discount-factor
/// lookup. The model year fraction drives carry and option pricing.
///
/// # Discrete Dividend Handling
///
/// For European expiry, when `discrete_dividends` contains future dividends (ex-date > as_of
/// and ex-date <= expiry), the escrowed dividend model is applied:
/// - Spot is adjusted: `S* = S - Σ D_i × e^{-r × t_i}`
/// - Dividend yield `q` is set to 0.0 (dividends are already priced into S*)
///
/// This is the QuantLib-standard approach for discrete dividends in Black-Scholes.
fn collect_base_inputs_detailed(
    inst: &EquityOption,
    curves: &MarketContext,
    as_of: Date,
) -> Result<(
    EquityOptionInputs,
    f64,
    f64,
    bool,
    std::sync::Arc<finstack_quant_core::market_data::term_structures::DiscountCurve>,
)> {
    // The curve evaluates the economic discount factor on its own day-count
    // clock. Black–Scholes uses the configured model day count, so bridge the two
    // clocks with an effective rate satisfying exp(-r * t_vol) = df.
    let disc_curve = curves.get_discount(inst.discount_curve_id.as_str())?;
    let df = disc_curve.df_between_dates(as_of, inst.expiry)?;
    let payment_date = inst.payment_date.unwrap_or(inst.expiry);
    let (payment_df, payment_scale) = if payment_date == inst.expiry {
        (df, 1.0)
    } else {
        let p_df = disc_curve.df_between_dates(as_of, payment_date)?;
        (p_df, p_df / df)
    };

    // The instrument declares the model time for discounting, carry and exercise.
    let model_clock = VolatilityClock::new(as_of, inst.day_count, DayCountContextState::default())?;
    let t_vol = model_clock.expiry_time(inst.expiry)?;
    if !t_vol.is_finite() || t_vol <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "live equity option requires positive model time from {as_of} to {}",
            inst.expiry
        )));
    }
    // Effective BSM rate on the vol clock — see the two-clock note above.
    // A non-positive/non-finite df means a corrupted curve; error rather than
    // derive an infinite rate that would poison the Black–Scholes price.
    let r = finstack_quant_valuations_core::instruments::pricing::discounting::zero_rate_from_df(
        df,
        t_vol,
        "EquityOption discount curve",
    )?;

    let spot_scalar = curves.get_price(&inst.spot_id)?;
    let raw_spot =
        finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
            spot_scalar,
            inst.currency,
        )?;

    // The tree owns the escrow. It needs the unadjusted ex-phase spot and
    // an independently supplied yield net of the listed cash distributions.
    if inst.exercise_style != ExerciseStyle::European {
        let q=finstack_quant_valuations_core::instruments::pricing::market_inputs::resolve_optional_dividend_yield(curves,inst.div_yield_id.as_ref())?;
        return Ok((
            EquityOptionInputs {
                spot: raw_spot,
                r,
                q,
                sigma: 0.0,
                quote_to_model_scale: 1.0,
                t_vol,
                payment_date,
                payment_df,
                payment_scale,
            },
            raw_spot,
            0.0,
            has_future_discrete_dividends(inst, as_of),
            disc_curve,
        ));
    }
    let future_divs = if inst.discrete_dividends.is_empty() {
        Vec::new()
    } else {
        future_dividends(inst, disc_curve.as_ref(), as_of)?
    };
    let has_divs = !future_divs.is_empty();
    let div_pv: f64 = if has_divs {
        future_divs
            .iter()
            .filter(|(t, _)| *t > 0.0)
            .map(|(_, d)| *d)
            .sum()
    } else {
        0.0
    };

    let q = finstack_quant_valuations_core::instruments::pricing::market_inputs::resolve_optional_dividend_yield(
        curves,
        inst.div_yield_id.as_ref(),
    )?;
    // Apply discrete cash dividends without suppressing continuous yield `q`.
    let spot = if has_divs {
        adjust_spot_for_discrete_dividends(raw_spot, 0.0, &future_divs)?
    } else {
        raw_spot
    };

    Ok((
        EquityOptionInputs {
            spot,
            r,
            q,
            sigma: 0.0,
            quote_to_model_scale: 1.0,
            t_vol,
            payment_date,
            payment_df,
            payment_scale,
        },
        raw_spot,
        div_pv,
        has_divs,
        disc_curve,
    ))
}

/// Qualify the live Black equity surface and its calibration clock.
pub(super) fn equity_surface_clock<'a>(
    surface: &'a VolSurface,
    inst: &EquityOption,
    source_date: Date,
    requires_matching_clock: bool,
) -> Result<&'a VolatilityClock> {
    surface.require_secondary_axis(VolSurfaceAxis::Strike)?;
    surface.require_quote_type(VolQuoteType::BlackLognormal)?;
    let clock = surface.expiry_clock().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "equity volatility surface '{}' requires an expiry_clock for dated pricing",
            surface.id()
        ))
    })?;
    if clock.get_reference_date() != source_date {
        return Err(finstack_quant_core::Error::Validation(format!(
            "equity volatility surface '{}' expiry_clock is anchored on {}, expected {source_date}",
            surface.id(),
            clock.get_reference_date()
        )));
    }
    if requires_matching_clock
        && (clock.get_day_count() != inst.day_count
            || clock.get_context() != &DayCountContextState::default())
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "equity volatility surface '{}' requires matching source and model clocks for intermediate dates",
            surface.id()
        )));
    }
    Ok(clock)
}

pub(crate) struct DetailedEquityInputs {
    pub(crate) inputs: EquityOptionInputs,
    pub(crate) raw_spot: f64,
    pub(crate) div_pv: f64,
    pub(crate) disc_curve:
        std::sync::Arc<finstack_quant_core::market_data::term_structures::DiscountCurve>,
    pub(crate) surface: Option<std::sync::Arc<VolSurface>>,
    pub(crate) source_sigma: f64,
}

/// Collect market inputs plus reusable resolved handles for European Black pricing & Greeks.
pub(crate) fn collect_detailed_inputs(
    inst: &EquityOption,
    curves: &MarketContext,
    as_of: Date,
) -> Result<DetailedEquityInputs> {
    let (mut inputs, raw_spot, div_pv, has_divs, disc_curve) =
        collect_base_inputs_detailed(inst, curves, as_of)?;
    if let Some(sigma) = inst
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility
    {
        let sigma = validate_sigma(sigma)?;
        inputs.sigma = sigma;
        return Ok(DetailedEquityInputs {
            inputs,
            raw_spot,
            div_pv,
            disc_curve,
            surface: None,
            source_sigma: sigma,
        });
    }

    let surface = curves.get_surface(inst.vol_surface_id.as_str())?;
    let requires_matching_clock = inst.exercise_style != ExerciseStyle::European || has_divs;
    let clock = equity_surface_clock(&surface, inst, as_of, requires_matching_clock)?;
    let source_time = clock.expiry_time(inst.expiry)?;
    if source_time <= 0.0 || !source_time.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "equity volatility expiry_clock gives invalid time {source_time} to {}",
            inst.expiry
        )));
    }
    let source_sigma = validate_sigma(
        VolSource::Surface(std::sync::Arc::clone(&surface))
            .quote(
                VolPoint::Strike {
                    expiry: source_time,
                    strike: inst.strike,
                },
                VolBoundary::Flat,
            )?
            .require_convention(VolatilityConvention::Lognormal)?
            .sigma,
    )?;
    // Preserve the terminal variance and report vega in source quote units.
    inputs.quote_to_model_scale = source_time.sqrt() / inputs.t_vol.sqrt();
    inputs.sigma = validate_sigma(source_sigma * inputs.quote_to_model_scale)?;
    Ok(DetailedEquityInputs {
        inputs,
        raw_spot,
        div_pv,
        disc_curve,
        surface: Some(surface),
        source_sigma,
    })
}

/// Collect market inputs without requiring a volatility surface (for `implied_vol`).
pub(crate) fn collect_base_inputs_for_iv(
    inst: &EquityOption,
    curves: &MarketContext,
    as_of: Date,
) -> Result<EquityOptionInputs> {
    collect_base_inputs_detailed(inst, curves, as_of).map(|(inputs, _, _, _, _)| inputs)
}

/// Collect market inputs for equity option pricing.
///
/// Fetches discount curve, spot, dividend yield (with discrete dividend
/// adjustment if configured), and volatility surface. Validates that effective
/// rate `r` and volatility `sigma` are well-defined when `t_vol > 0`.
pub(crate) fn collect_inputs(
    inst: &EquityOption,
    curves: &MarketContext,
    as_of: Date,
) -> Result<EquityOptionInputs> {
    Ok(collect_detailed_inputs(inst, curves, as_of)?.inputs)
}

pub(crate) fn early_exercise_market_params(
    inst: &EquityOption,
    curves: &MarketContext,
    as_of: Date,
) -> Result<OptionMarketParams> {
    let inputs = collect_inputs(inst, curves, as_of)?;
    let params = OptionMarketParams {
        spot: inputs.spot,
        strike: inst.strike,
        rate: inputs.r,
        dividend_yield: inputs.q,
        volatility: inputs.sigma,
        time_to_expiry: inputs.t_vol,
        option_type: inst.option_type,
    };
    params.validate()?;
    Ok(params)
}

/// Adjust spot price for discrete dividends using the present-value method.
///
/// This is the QuantLib-standard approach for handling discrete dividends in
/// the Black-Scholes framework. The adjusted spot replaces the original spot
/// in all BS formulas (pricing, Greeks, implied vol):
///
/// ```text
/// S_adj = S - Σ D_i × e^{-r × t_i}
/// ```
///
/// where:
/// - `S` = current spot price
/// - `D_i` = dividend amount at time `t_i`
/// - `r` = risk-free rate
/// - `t_i` = time to dividend payment in years (only dividends before expiry)
///
/// # Arguments
///
/// * `spot` - Current spot price of the underlying
/// * `rate` - Risk-free rate (annualized, continuous compounding)
/// * `dividends` - Slice of `(time_to_payment, dividend_amount)` pairs
///   where `time_to_payment` is in years from valuation date
///
/// # Errors
///
/// Returns a validation error when spot is non-finite/non-positive or when
/// the present value of future dividends is greater than or equal to spot.
///
/// # References
///
/// - Hull, J. C. (2018). *Options, Futures, and Other Derivatives*, Chapter 15. `docs/REFERENCES.md#hull-options-futures`
/// - QuantLib: `DividendVanillaOption` with `AnalyticEuropeanEngine`
pub(crate) fn adjust_spot_for_discrete_dividends(
    spot: f64,
    rate: f64,
    dividends: &[(f64, f64)],
) -> Result<f64> {
    if !spot.is_finite() || spot <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "discrete-dividend spot must be finite and positive, got {spot}"
        )));
    }
    let pv_dividends: f64 = dividends
        .iter()
        .filter(|(t, _)| *t > 0.0)
        .map(|(t, d)| d * (-rate * t).exp())
        .sum();
    let adjusted = spot - pv_dividends;
    if !adjusted.is_finite() || adjusted <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "escrowed-dividend model invalid: spot={spot}, PV(dividends)={pv_dividends}, \
             adjusted_spot={adjusted}; use an explicit dividend-jump model"
        )));
    }
    Ok(adjusted)
}

/// Sensitivity of the escrowed (dividend-adjusted) spot to the risk-free rate.
///
/// With the escrowed-dividend model `S* = S − Σ D_i · e^{−r·t_i}`, the adjusted
/// spot itself depends on `r`:
///
/// ```text
/// ∂S*/∂r = Σ D_i · t_i · e^{−r·t_i}
/// ```
///
/// This term is required to obtain a correct rho: the Black–Scholes `rho`
/// computed from `S*` holds `S*` fixed and therefore misses the
/// `∂V/∂S* · ∂S*/∂r` contribution. Total rho is
/// `rho_total = rho_BS(S*) + delta(S*) · ∂S*/∂r`.
///
/// Returns `0.0` when no future dividends are present (the adjusted spot is
/// then rate-independent). Invalid non-positive adjusted spots are rejected by
/// [`adjust_spot_for_discrete_dividends`] before this derivative is used.
#[must_use]
pub(crate) fn escrowed_spot_drho(rate: f64, dividends: &[(f64, f64)]) -> f64 {
    dividends
        .iter()
        .filter(|(t, _)| *t > 0.0)
        .map(|(t, d)| d * t * (-rate * t).exp())
        .sum()
}
