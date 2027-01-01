//! Black–Scholes / tree pricing and cash greeks for equity options.

use super::inputs::{
    DetailedEquityInputs, EquityOptionInputs, collect_detailed_inputs, collect_inputs,
    early_exercise_market_params, future_discrete_dividends, future_dividends,
    resolve_lifecycle_value, resolve_lifecycle_value_raw,
};
use crate::equity_option::types::EquityOption;
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::units::DECIMAL_TO_PERCENT;
use finstack_quant_core::money::Money;
use finstack_quant_models::closed_form::{bs_greeks, bs_price};
use finstack_quant_models::trees::binomial_tree::{
    BinomialTree, DividendPhase, DividendReserve, LatticeExercise,
};
use finstack_quant_models::types::ExerciseStyle;
use finstack_quant_models::types::{OptionMarketParams, OptionType};
use finstack_quant_valuations_core::instruments::pricing::equity_lattice::aligned_lattice_nodes;
use finstack_quant_valuations_core::instruments::{
    Instrument, OptionGreekKind, OptionGreeks, SettlementType,
};
use finstack_quant_valuations_core::metrics::{MetricContext, MetricId, MetricSeed};
use finstack_quant_valuations_core::pricer::PricingError;
use finstack_quant_valuations_core::pricer::expect_inst;
use finstack_quant_valuations_core::results::ValuationResult;
use std::sync::Arc;

/// Cached market inputs and unit price seeded from European Black–Scholes base valuation.
#[derive(Debug, Clone)]
pub(crate) struct EuropeanValuation {
    pub(crate) inputs: EquityOptionInputs,
    pub(crate) unit_price: f64,
    pub(crate) raw_spot: f64,
    pub(crate) div_pv: f64,
    pub(crate) disc_curve: Arc<finstack_quant_core::market_data::term_structures::DiscountCurve>,
    pub(crate) surface: Option<Arc<finstack_quant_core::market_data::surfaces::VolSurface>>,
    pub(crate) source_sigma: f64,
}

impl MetricSeed for EuropeanValuation {
    fn seed(&self, context: &mut MetricContext) {
        context.set_ext(self.clone());
    }
}

enum ValuationSeed {
    Tree(TreeValuation),
    European(EuropeanValuation),
}

/// Present value using Black–Scholes; result currency is the instrument currency.
pub(crate) fn compute_pv(
    inst: &EquityOption,
    curves: &MarketContext,
    as_of: Date,
) -> Result<Money> {
    let raw = compute_pv_raw(inst, curves, as_of)?;
    Money::from_model_value(raw, inst.currency)
}

/// Raw full-precision present value using Black–Scholes / binomial tree.
pub(crate) fn compute_pv_raw(
    inst: &EquityOption,
    curves: &MarketContext,
    as_of: Date,
) -> Result<f64> {
    Ok(price_raw_with_seed(inst, curves, as_of, false)?.0)
}

fn price_with_seed(
    inst: &EquityOption,
    curves: &MarketContext,
    as_of: Date,
    seed_european: bool,
) -> Result<(Money, Option<ValuationSeed>)> {
    let (raw, seed) = price_raw_with_seed(inst, curves, as_of, seed_european)?;
    Ok((Money::from_model_value(raw, inst.currency)?, seed))
}

fn price_raw_with_seed(
    inst: &EquityOption,
    curves: &MarketContext,
    as_of: Date,
    seed_european: bool,
) -> Result<(f64, Option<ValuationSeed>)> {
    if let Some(value) = resolve_lifecycle_value_raw(inst, curves, as_of)? {
        return Ok((value, None));
    }
    let ccy = inst.currency;
    let (unit_price, seed) = match inst.exercise_style {
        ExerciseStyle::European => {
            if seed_european {
                let DetailedEquityInputs {
                    inputs,
                    raw_spot,
                    div_pv,
                    disc_curve,
                    surface,
                    source_sigma,
                } = collect_detailed_inputs(inst, curves, as_of)?;
                let unit_price = bs_price(&OptionMarketParams {
                    spot: inputs.spot,
                    strike: inst.strike,
                    rate: inputs.r,
                    dividend_yield: inputs.q,
                    volatility: inputs.sigma,
                    time_to_expiry: inputs.t_vol,
                    option_type: inst.option_type,
                })? * inputs.payment_scale();
                let checked = finstack_quant_models::closed_form::checked_closed_form_value(
                    unit_price,
                    "equity option unit price",
                )?;
                return Ok((
                    checked * inst.quantity,
                    Some(ValuationSeed::European(EuropeanValuation {
                        inputs,
                        unit_price: checked,
                        raw_spot,
                        div_pv,
                        disc_curve,
                        surface,
                        source_sigma,
                    })),
                ));
            }
            let inputs = collect_inputs(inst, curves, as_of)?;
            (
                bs_price(&OptionMarketParams {
                    spot: inputs.spot,
                    strike: inst.strike,
                    rate: inputs.r,
                    dividend_yield: inputs.q,
                    volatility: inputs.sigma,
                    time_to_expiry: inputs.t_vol,
                    option_type: inst.option_type,
                })? * inputs.payment_scale(),
                None,
            )
        }
        ExerciseStyle::American | ExerciseStyle::Bermudan => {
            let state = TreeValuation::new(inst, curves, as_of)?;
            finstack_quant_models::capture::update_tree(|tree| {
                tree.quantity = Some(inst.quantity);
                tree.currency = Some(ccy.to_string());
                tree.basis = Some("equity_unit_premium".into());
            });
            (state.unit_price, Some(ValuationSeed::Tree(state)))
        }
    };

    let unit_price = finstack_quant_models::closed_form::checked_closed_form_value(
        unit_price,
        "equity option unit price",
    )?;
    Ok((unit_price * inst.quantity, seed))
}
/// Cash greeks for an equity option (scaled by contract size; vega per 1% vol,
/// rho per 1bp).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct EquityOptionGreeks {
    /// Delta: sensitivity to underlying price (scaled by contract size)
    pub delta: f64,
    /// Gamma: rate of change of delta with respect to underlying price
    pub gamma: f64,
    /// Currency PV change per one percentage point of the active quoted volatility.
    pub vega: f64,
    /// Theta: smooth time decay per reporting day. European cash-dividend
    /// theta holds each remaining cashflow's zero yield fixed and excludes
    /// the discontinuous spot change on an ex-dividend date.
    pub theta: f64,
    /// Rho: currency PV per positive basis point on the option model clock.
    pub rho: f64,
}

/// Compute greeks consistent with the pricing inputs.
///
/// Uses proper day count handling:
/// - Rate lookups use the discount curve's day count
/// - Volatility lookup uses the source expiry clock and pricing uses the model day count
///
/// European theta holds spot, model-equivalent volatility, and the current zero yield for each
/// remaining cashflow fixed while shortening model times. Cash-dividend theta
/// excludes the ex-date jump, which belongs in a dated scenario revaluation.
///
/// # Arguments
///
/// * `inst` - Equity option and contractual exercise dates.
/// * `curves` - Discount, carry, volatility and spot market data.
/// * `as_of` - Valuation date of the requested risk.
pub(crate) fn compute_greeks(
    inst: &EquityOption,
    curves: &MarketContext,
    as_of: Date,
) -> Result<EquityOptionGreeks> {
    if let Some(lifecycle_value) = resolve_lifecycle_value(inst, curves, as_of)? {
        if inst.quantity == 0.0 {
            return Ok(EquityOptionGreeks::default());
        }
        let delta = match (inst.exercise, inst.settlement) {
            (Some(exercise), SettlementType::Physical)
                if exercise.exercised
                    && !exercise.discharged
                    && as_of <= exercise.settlement_date =>
            {
                let q = finstack_quant_valuations_core::instruments::pricing::market_inputs::resolve_optional_dividend_yield(
                    curves,
                    inst.div_yield_id.as_ref(),
                )?;
                let t = inst.day_count.year_fraction(
                    as_of,
                    exercise.settlement_date,
                    DayCountContext::default(),
                )?;
                let carry = (-q * t).exp();
                let direction = match inst.option_type {
                    OptionType::Call => 1.0,
                    OptionType::Put => -1.0,
                };
                direction * carry * inst.quantity
            }
            _ => 0.0,
        };
        let mut rho = 0.0;
        let mut theta = 0.0;
        if let Some(exercise) = inst
            .exercise
            .filter(|e| e.exercised && !e.discharged && as_of < e.settlement_date)
        {
            let t = inst.day_count.year_fraction(
                as_of,
                exercise.settlement_date,
                DayCountContext::default(),
            )?;
            if t.is_finite() && t > 0.0 {
                let disc = curves.get_discount(inst.discount_curve_id.as_str())?;
                let df = disc.df_between_dates(as_of, exercise.settlement_date)?;
                let r = -df.ln() / t;
                let days = inst.metric_pricing_overrides.theta_days_per_year();
                match inst.settlement {
                    SettlementType::Cash => {
                        rho = -t * lifecycle_value.amount() * 1e-4;
                        theta = r * lifecycle_value.amount() / days;
                    }
                    SettlementType::Physical => {
                        let direction = if inst.option_type == OptionType::Call {
                            1.0
                        } else {
                            -1.0
                        };
                        let strike_pv = inst.strike * df;
                        let mut rate_exposure = t * strike_pv;
                        let q = finstack_quant_valuations_core::instruments::pricing::market_inputs::resolve_optional_dividend_yield(
                            curves,
                            inst.div_yield_id.as_ref(),
                        )?;
                        let spot = finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
                            curves.get_price(&inst.spot_id)?,
                            inst.currency,
                        )?;
                        let mut time_exposure = -r * strike_pv + q * spot * (-q * t).exp();
                        for event in inst.discrete_dividends.iter().filter(|event| {
                            event.get_ex_date() > as_of
                                && event.get_ex_date() <= exercise.settlement_date
                        }) {
                            let pay_date = event.get_pay_date();
                            let dt = inst.day_count.year_fraction(
                                as_of,
                                pay_date,
                                DayCountContext::default(),
                            )?;
                            if dt.is_finite() && dt > 0.0 {
                                let dividend_df = disc.df_between_dates(as_of, pay_date)?;
                                let pv = event.get_amount().amount() * dividend_df;
                                rate_exposure += dt * pv;
                                time_exposure += dividend_df.ln() / dt * pv;
                            }
                        }
                        rho = direction * inst.quantity * rate_exposure * 1e-4;
                        theta = direction * inst.quantity * time_exposure / days;
                    }
                }
            }
        }
        return Ok(EquityOptionGreeks {
            delta,
            rho,
            theta,
            ..Default::default()
        });
    }
    match inst.exercise_style {
        ExerciseStyle::European => {
            let inputs = collect_inputs(inst, curves, as_of)?;
            compute_european_greeks_from_inputs(inst, curves, as_of, &inputs, None)
        }
        ExerciseStyle::American | ExerciseStyle::Bermudan => {
            finstack_quant_models::capture::without_capture(|| {
                let state = TreeValuation::new(inst, curves, as_of)?;
                let bumps = &inst.metric_pricing_overrides.bump_config;
                let spot_bump = bumps.spot_bump_decimal.unwrap_or(0.01);
                let vol_bump = bumps.vol_bump_decimal.unwrap_or(0.01);
                let rate_bump = bumps.rate_bump_bp.unwrap_or(100.0) * 1e-4;
                let theta_period = inst
                    .metric_pricing_overrides
                    .theta_period
                    .unwrap_or_else(finstack_quant_core::dates::Tenor::daily);
                Ok(EquityOptionGreeks {
                    delta: state.delta(spot_bump)? * inst.quantity,
                    gamma: state.gamma(spot_bump)? * inst.quantity,
                    vega: state.vega(inst, as_of, vol_bump)? * inst.quantity,
                    theta: state.theta(inst, as_of, theta_period)? * inst.quantity,
                    rho: state.rho(rate_bump)? * inst.quantity,
                })
            })
        }
    }
}

/// Compute European analytical Greeks from already-collected inputs and optional discount curve.
pub(crate) fn compute_european_greeks_from_inputs(
    inst: &EquityOption,
    curves: &MarketContext,
    as_of: Date,
    inputs: &EquityOptionInputs,
    disc_curve: Option<&finstack_quant_core::market_data::term_structures::DiscountCurve>,
) -> Result<EquityOptionGreeks> {
    let (spot, r, q, sigma, t) = (inputs.spot, inputs.r, inputs.q, inputs.sigma, inputs.t_vol);
    let greeks_unit = bs_greeks(&OptionMarketParams {
        spot,
        strike: inst.strike,
        rate: r,
        volatility: sigma,
        time_to_expiry: t,
        dividend_yield: q,
        option_type: inst.option_type,
    })?
    .ok_or_else(|| {
        finstack_quant_core::Error::Validation(
            "live European equity option Greeks are unavailable at zero volatility or expiry"
                .into(),
        )
    })?;

    let needs_curve = !inst.discrete_dividends.is_empty() || inputs.payment_date != inst.expiry;
    let owned_curve;
    let curve_opt = if needs_curve {
        Some(match disc_curve {
            Some(c) => c,
            None => {
                owned_curve = curves.get_discount(inst.discount_curve_id.as_str())?;
                owned_curve.as_ref()
            }
        })
    } else {
        None
    };

    let (rho, theta) = if inst.discrete_dividends.is_empty() {
        (greeks_unit.get_rho_r(), greeks_unit.get_theta())
    } else {
        let curve = curve_opt.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "missing discount curve for discrete-dividend Greeks".into(),
            )
        })?;
        let future_divs = future_dividends(inst, curve, as_of)?;
        if future_divs.is_empty() {
            (greeks_unit.get_rho_r(), greeks_unit.get_theta())
        } else {
            let curve_dc = curve.day_count();
            let mut ds_star_dr = 0.0;
            let mut dividend_carry = 0.0;
            for event in future_discrete_dividends(inst, as_of) {
                let ex_date = event.get_ex_date();
                let pay_date = event.get_pay_date();
                let amount = event.get_amount().amount();
                let t_div =
                    inst.day_count
                        .year_fraction(as_of, ex_date, DayCountContext::default())?;
                if t_div > 0.0 {
                    let df = curve.df_between_dates(as_of, pay_date)?;
                    let pv = amount * df;
                    let t_pay_curve =
                        curve_dc.year_fraction(as_of, pay_date, DayCountContext::default())?;
                    if t_pay_curve > 0.0 {
                        ds_star_dr += t_pay_curve * pv;
                    }
                    let t_pay = inst.day_count.year_fraction(
                        as_of,
                        pay_date,
                        DayCountContext::default(),
                    )?;
                    if t_pay > 0.0 {
                        let zero_yield = -df.ln() / t_pay;
                        dividend_carry += zero_yield * pv;
                    }
                }
            }
            let rho = greeks_unit.get_rho_r() + greeks_unit.get_delta() * ds_star_dr;
            let theta = greeks_unit.get_theta() - greeks_unit.get_delta() * dividend_carry;
            (rho, theta)
        }
    };

    let scale = inst.quantity;
    let payment_scale = inputs.payment_scale();
    // Product rule for payment_scale = D(V, P) / D(V, E) under a parallel curve shift:
    // d(payment_scale)/dr = -(T_pay - T_exp) * payment_scale.
    let rho = if inputs.payment_date != inst.expiry {
        let curve = curve_opt.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "missing discount curve for payment-date rho adjustment".into(),
            )
        })?;
        let curve_dc = curve.day_count();
        let t_pay_curve =
            curve_dc.year_fraction(as_of, inputs.payment_date, DayCountContext::default())?;
        let t_exp_curve = curve_dc.year_fraction(as_of, inst.expiry, DayCountContext::default())?;
        let unit_expiry = bs_price(&OptionMarketParams {
            spot,
            strike: inst.strike,
            rate: r,
            dividend_yield: q,
            volatility: sigma,
            time_to_expiry: t,
            option_type: inst.option_type,
        })?;
        rho - unit_expiry * (t_pay_curve - t_exp_curve)
    } else {
        rho
    };
    Ok(EquityOptionGreeks {
        delta: greeks_unit.get_delta() * payment_scale * scale,
        gamma: greeks_unit.get_gamma() * payment_scale * scale,
        vega: greeks_unit.get_vega() * inputs.quote_to_model_scale * payment_scale * scale
            / DECIMAL_TO_PERCENT,
        theta: theta * payment_scale * scale / inst.metric_pricing_overrides.theta_days_per_year(),
        rho: rho * payment_scale * scale * 0.0001,
    })
}

#[derive(Clone, Copy)]
struct EuropeanFdSecondOrderCache {
    spot_bump_bits: u64,
    vol_bump_bits: u64,
    vanna: Option<f64>,
    volga: Option<f64>,
}

#[derive(Clone, Copy)]
struct EuropeanFdInputs {
    raw_spot: f64,
    div_pv: f64,
    r: f64,
    q: f64,
    t_vol: f64,
    source_sigma: f64,
    scale: f64,
    payment_scale: f64,
    min_vol: f64,
    unit_base_pv: Option<f64>,
}

fn eval_european_fd_second_order(
    inst: &EquityOption,
    inputs: EuropeanFdInputs,
    bumps: finstack_quant_valuations_core::instruments::GreekBumps,
    kind: OptionGreekKind,
) -> Result<Option<f64>> {
    use finstack_quant_models::closed_form::checked_closed_form_value;
    use finstack_quant_valuations_core::instruments::pricing::volatility::validate_sigma;
    use finstack_quant_valuations_core::metrics::VOL_POINTS_PER_ABSOLUTE_VOL;

    let EuropeanFdInputs {
        raw_spot,
        div_pv,
        r,
        q,
        t_vol,
        source_sigma,
        scale,
        payment_scale,
        min_vol,
        unit_base_pv,
    } = inputs;

    if !min_vol.is_finite() || min_vol < bumps.vol_bump_decimal {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Central volatility Greeks require active minimum volatility ({min_vol}) >= bump ({})",
            bumps.vol_bump_decimal
        )));
    }
    let k_abs = bumps.vol_bump_decimal;
    let sigma_up = validate_sigma((source_sigma + k_abs) * scale)?;
    let sigma_down = validate_sigma((source_sigma - k_abs) * scale)?;

    let value = match kind {
        OptionGreekKind::Vanna => {
            let rel = bumps.spot_bump_decimal;
            if !rel.is_finite() || !(rel > 0.0 && rel < 1.0) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "spot bump fraction must be finite and in (0, 1), got {rel}"
                )));
            }
            let raw_up = raw_spot * (1.0 + rel);
            let raw_down = raw_spot * (1.0 - rel);
            if !raw_up.is_finite()
                || !raw_down.is_finite()
                || raw_down <= 0.0
                || raw_down >= raw_spot
                || raw_up <= raw_spot
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "spot bump fraction {rel} collapsed or inverted represented spot nodes around {raw_spot}"
                )));
            }
            let spot_span = raw_up - raw_down;
            let spot_up = raw_up - div_pv;
            let spot_down = raw_down - div_pv;
            if !spot_up.is_finite() || spot_up <= 0.0 || !spot_down.is_finite() || spot_down <= 0.0
            {
                return Ok(None);
            }
            let price_at = |s: f64, sig: f64| -> Result<f64> {
                let unit = checked_closed_form_value(
                    bs_price(&OptionMarketParams {
                        spot: s,
                        strike: inst.strike,
                        rate: r,
                        dividend_yield: q,
                        volatility: sig,
                        time_to_expiry: t_vol,
                        option_type: inst.option_type,
                    })?,
                    "equity option unit price",
                )?;
                Ok(unit * payment_scale * inst.quantity)
            };
            let v_pp = price_at(spot_up, sigma_up)?;
            let v_pm = price_at(spot_up, sigma_down)?;
            let v_mp = price_at(spot_down, sigma_up)?;
            let v_mm = price_at(spot_down, sigma_down)?;
            let vol_span = 2.0 * k_abs * VOL_POINTS_PER_ABSOLUTE_VOL;
            finstack_quant_valuations_core::metrics::central_mixed_spans(
                v_pp, v_pm, v_mp, v_mm, spot_span, vol_span,
            )?
        }
        OptionGreekKind::Volga => {
            let spot_base = raw_spot - div_pv;
            if !spot_base.is_finite() || spot_base <= 0.0 {
                return Ok(None);
            }
            let price_at = |sig: f64| -> Result<f64> {
                let unit = checked_closed_form_value(
                    bs_price(&OptionMarketParams {
                        spot: spot_base,
                        strike: inst.strike,
                        rate: r,
                        dividend_yield: q,
                        volatility: sig,
                        time_to_expiry: t_vol,
                        option_type: inst.option_type,
                    })?,
                    "equity option unit price",
                )?;
                Ok(unit * payment_scale * inst.quantity)
            };
            let base_pv = match unit_base_pv {
                Some(unit) => unit * inst.quantity,
                None => {
                    let sigma_base = validate_sigma(source_sigma * scale)?;
                    price_at(sigma_base)?
                }
            };
            let v_up = price_at(sigma_up)?;
            let v_down = price_at(sigma_down)?;
            let width = k_abs * VOL_POINTS_PER_ABSOLUTE_VOL;
            (v_up - 2.0 * base_pv + v_down) / (width * width)
        }
        _ => return Ok(None),
    };

    if !value.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "fd_{} produced non-finite result: {value}",
            match kind {
                OptionGreekKind::Vanna => "vanna",
                OptionGreekKind::Volga => "volga",
                _ => "greek",
            }
        )));
    }
    Ok(Some(value))
}

/// Fast direct finite-difference Vanna / Volga using `MetricContext` seeds and per-context cache.
pub(crate) fn compute_european_fd_second_order_ctx(
    inst: &EquityOption,
    context: &mut MetricContext,
    bumps: finstack_quant_valuations_core::instruments::GreekBumps,
    kind: OptionGreekKind,
) -> Result<Option<f64>> {
    use finstack_quant_core::market_data::surfaces::VolInterpolationMode;

    let spot_bits = bumps.spot_bump_decimal.to_bits();
    let vol_bits = bumps.vol_bump_decimal.to_bits();
    let existing = context.ext::<EuropeanFdSecondOrderCache>().copied();
    if let Some(cache) = existing
        && cache.spot_bump_bits == spot_bits
        && cache.vol_bump_bits == vol_bits
    {
        match kind {
            OptionGreekKind::Vanna => {
                if let Some(v) = cache.vanna {
                    return Ok(Some(v));
                }
            }
            OptionGreekKind::Volga => {
                if let Some(v) = cache.volga {
                    return Ok(Some(v));
                }
            }
            _ => return Ok(None),
        }
    }

    let fd_inputs = if let Some(seed) = context.ext::<EuropeanValuation>() {
        if inst.exercise_style != ExerciseStyle::European {
            return Ok(None);
        }
        if let Some(surface) = seed.surface.as_ref()
            && !surface.is_flat()
            && surface.interpolation_mode() != VolInterpolationMode::Vol
        {
            return Ok(None);
        }
        let min_vol = match seed.surface.as_ref() {
            Some(surface) => finstack_quant_valuations_core::metrics::min_grid_vol(surface)?
                .ok_or_else(|| {
                    finstack_quant_core::Error::Validation(format!(
                        "volatility grid '{}' has no values",
                        inst.vol_surface_id
                    ))
                })?,
            None => seed.source_sigma,
        };
        Some(EuropeanFdInputs {
            raw_spot: seed.raw_spot,
            div_pv: seed.div_pv,
            r: seed.inputs.r,
            q: seed.inputs.q,
            t_vol: seed.inputs.t_vol,
            source_sigma: seed.source_sigma,
            scale: seed.inputs.quote_to_model_scale,
            payment_scale: seed.inputs.payment_scale(),
            min_vol,
            unit_base_pv: Some(seed.unit_price),
        })
    } else {
        None
    };

    let val = if let Some(inputs) = fd_inputs {
        eval_european_fd_second_order(inst, inputs, bumps, kind)?
    } else {
        compute_european_fd_second_order(inst, &context.curves, context.as_of, bumps, kind)?
    };

    if let Some(v) = val {
        let mut next = existing
            .filter(|c| c.spot_bump_bits == spot_bits && c.vol_bump_bits == vol_bits)
            .unwrap_or(EuropeanFdSecondOrderCache {
                spot_bump_bits: spot_bits,
                vol_bump_bits: vol_bits,
                vanna: None,
                volga: None,
            });
        match kind {
            OptionGreekKind::Vanna => next.vanna = Some(v),
            OptionGreekKind::Volga => next.volga = Some(v),
            _ => {}
        }
        context.set_ext(next);
    }
    Ok(val)
}

/// Fast direct finite-difference Vanna / Volga for live European Black–Scholes
/// equity options when surface interpolation is additive-invariant (Vol mode,
/// flat surface, or implied-vol quote override). Returns `Ok(None)` when the
/// caller should fall back to generic `MarketContext` bump-and-reprice.
pub(crate) fn compute_european_fd_second_order(
    inst: &EquityOption,
    curves: &MarketContext,
    as_of: Date,
    bumps: finstack_quant_valuations_core::instruments::GreekBumps,
    kind: OptionGreekKind,
) -> Result<Option<f64>> {
    use finstack_quant_core::market_data::surfaces::VolInterpolationMode;

    if inst.exercise_style != ExerciseStyle::European {
        return Ok(None);
    }
    if !matches!(kind, OptionGreekKind::Vanna | OptionGreekKind::Volga) {
        return Ok(None);
    }
    if inst
        .exercise
        .as_ref()
        .is_some_and(|exercise| exercise.date <= as_of)
        || as_of >= inst.expiry
    {
        return Ok(Some(0.0));
    }

    let detailed = super::inputs::collect_detailed_inputs(inst, curves, as_of)?;
    finstack_quant_core::validation::validate_f64_positive(
        detailed.raw_spot,
        "spot price for equity second-order greek",
    )?;
    let min_vol = match detailed.surface.as_ref() {
        None => detailed.source_sigma,
        Some(surface) => {
            if !surface.is_flat() && surface.interpolation_mode() != VolInterpolationMode::Vol {
                return Ok(None);
            }
            finstack_quant_valuations_core::metrics::min_grid_vol(surface)?.ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "volatility grid '{}' has no values",
                    inst.vol_surface_id
                ))
            })?
        }
    };

    eval_european_fd_second_order(
        inst,
        EuropeanFdInputs {
            raw_spot: detailed.raw_spot,
            div_pv: detailed.div_pv,
            r: detailed.inputs.r,
            q: detailed.inputs.q,
            t_vol: detailed.inputs.t_vol,
            source_sigma: detailed.source_sigma,
            scale: detailed.inputs.quote_to_model_scale,
            payment_scale: detailed.inputs.payment_scale(),
            min_vol,
            unit_base_pv: None,
        },
        bumps,
        kind,
    )
}

#[cfg(test)]
thread_local! {
    pub(super) static TREE_PRICES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[derive(Debug, Clone)]
struct PreparedEquityTree {
    tree: BinomialTree,
    rights: Option<Vec<usize>>,
    dividends: Vec<(usize, f64)>,
    /// Elapsed model years after expiry and same-day claims through the
    /// last supplied ex date. Carry shocks must revalue this reserve.
    later: Vec<(f64, f64)>,
}

impl PreparedEquityTree {
    fn new(inst: &EquityOption, as_of: Date, deterministic: bool) -> Result<Self> {
        let live = future_discrete_dividends(inst, as_of)
            .map(|event| (event.get_ex_date(), event.get_amount().amount()))
            .collect::<Vec<_>>();
        let mut dates = live.iter().map(|&(date, _)| date).collect::<Vec<_>>();
        if inst.exercise_style == ExerciseStyle::Bermudan {
            let schedule = inst.exercise_dates.as_deref().ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "Bermudan equity option requires exercise_dates".into(),
                )
            })?;
            if schedule.windows(2).any(|dates| dates[0] >= dates[1])
                || schedule.iter().any(|date| *date > inst.expiry)
            {
                return Err(finstack_quant_core::Error::Validation(
                    "invalid Bermudan exercise dates".into(),
                ));
            }
            dates.extend(
                schedule
                    .iter()
                    .copied()
                    .filter(|date| *date >= as_of && *date < inst.expiry),
            );
        }
        let lattice = aligned_lattice_nodes(
            &inst.instrument_pricing_overrides.model_config,
            201,
            as_of,
            inst.expiry,
            inst.day_count,
            &dates,
            deterministic,
        )?;
        let nodes = lattice.nodes;
        if inst.discrete_dividends.len() > lattice.budget {
            return Err(finstack_quant_core::Error::Validation(
                "equity dividend schedule exceeds the lattice budget".into(),
            ));
        }
        let mut later = Vec::new();
        let expiry =
            inst.day_count
                .year_fraction(as_of, inst.expiry, DayCountContext::default())?;
        let mut previous = expiry;
        for event in &inst.discrete_dividends {
            let date = event.get_ex_date();
            let amount = event.get_amount().amount();
            if date > inst.expiry {
                let time = inst
                    .day_count
                    .year_fraction(as_of, date, DayCountContext::default())?;
                if !time.is_finite() || time <= previous {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "post-expiry dividend on {date} collapses on the {:?} clock",
                        inst.day_count
                    )));
                }
                later.push((time - expiry, amount));
                previous = time;
            }
        }
        let dividends = live
            .iter()
            .zip(&nodes)
            .map(|(&(_, amount), &node)| (node, amount))
            .collect();
        // Date-only exercise settles on the ex-dividend side. American rights include
        // the trading opportunity immediately before an interior transfer.
        let rights =
            (inst.exercise_style == ExerciseStyle::Bermudan).then(|| nodes[live.len()..].to_vec());
        Ok(Self {
            tree: match inst
                .instrument_pricing_overrides
                .model_config
                .lattice_method
                .unwrap_or(
                    finstack_quant_valuations_core::instruments::pricing_overrides::LatticeMethod::LeisenReimer,
                ) {
                finstack_quant_valuations_core::instruments::pricing_overrides::LatticeMethod::LeisenReimer => {
                    BinomialTree::new(lattice.steps, lattice.budget)?
                }
                finstack_quant_valuations_core::instruments::pricing_overrides::LatticeMethod::Crr => {
                    BinomialTree::crr(lattice.steps, lattice.budget)?
                }
            },
            rights,
            dividends,
            later,
        })
    }

    fn price(&self, params: &OptionMarketParams) -> Result<f64> {
        let exercise = self
            .rights
            .as_deref()
            .map_or(LatticeExercise::American, LatticeExercise::Bermudan);
        #[cfg(test)]
        TREE_PRICES.with(|n| n.set(n.get() + 1));
        let mut reserve = finstack_quant_core::math::summation::NeumaierAccumulator::new();
        for &(elapsed, amount) in &self.later {
            reserve.add(finstack_quant_core::math::scale_mul_exp(
                amount,
                (params.dividend_yield - params.rate) * elapsed,
            )?)?;
        }
        self.tree.price_with_reserve(
            params,
            exercise,
            DividendReserve {
                origin: DividendPhase::Ex,
                jumps: &self.dividends,
                after_expiry: reserve.get_total()?,
                terminal: DividendPhase::Ex,
            },
        )
    }
}

/// The exact unscaled base price is needed for gamma and dated theta. It
/// cannot be recovered by dividing a rounded Money result by the position.
#[derive(Debug, Clone)]
pub(crate) struct TreeValuation {
    params: OptionMarketParams,
    tree: PreparedEquityTree,
    unit_price: f64,
}

impl MetricSeed for TreeValuation {
    fn seed(&self, context: &mut MetricContext) {
        context.set_ext(self.clone());
    }
}

impl TreeValuation {
    pub(crate) fn new(inst: &EquityOption, curves: &MarketContext, as_of: Date) -> Result<Self> {
        if inst.payment_date.is_some_and(|p| p != inst.expiry) {
            return Err(finstack_quant_core::Error::Validation(
                "Equity option tree model does not support a separate payment_date after expiry"
                    .into(),
            ));
        }
        let params = early_exercise_market_params(inst, curves, as_of)?;
        let tree = PreparedEquityTree::new(inst, as_of, params.volatility == 0.0)?;
        let unit_price = tree.price(&params)?;
        Ok(Self {
            params,
            tree,
            unit_price,
        })
    }

    pub(crate) fn greek(
        &self,
        inst: &EquityOption,
        as_of: Date,
        kind: OptionGreekKind,
        bumps: &finstack_quant_valuations_core::instruments::pricing_overrides::BumpConfig,
        theta_period: finstack_quant_core::dates::Tenor,
    ) -> Result<OptionGreeks> {
        let mut result = OptionGreeks::default();
        match kind {
            OptionGreekKind::Delta => {
                let frac = bumps.spot_bump_decimal.unwrap_or(0.01);
                result.delta = Some(self.delta(frac)? * inst.quantity);
            }
            OptionGreekKind::Gamma => {
                let frac = bumps.spot_bump_decimal.unwrap_or(0.01);
                result.gamma = Some(self.gamma(frac)? * inst.quantity);
            }
            OptionGreekKind::Vega => {
                let dv = bumps.vol_bump_decimal.unwrap_or(0.01);
                result.vega = Some(self.vega(inst, as_of, dv)? * inst.quantity);
            }
            OptionGreekKind::Theta => {
                result.theta = Some(self.theta(inst, as_of, theta_period)? * inst.quantity);
            }
            OptionGreekKind::Rho => {
                let dr = bumps.rate_bump_bp.unwrap_or(100.0) * 1e-4;
                result.rho_bp = Some(self.rho(dr)? * inst.quantity);
            }
            _ => {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "unsupported equity tree Greek {}",
                    kind.metric_id()
                )));
            }
        }
        Ok(result)
    }

    fn spot_pair(&self, h: f64) -> Result<(f64, f64)> {
        let mut p = self.params.clone();
        p.spot = self.params.spot + h;
        let up = self.tree.price(&p)?;
        p.spot = self.params.spot - h;
        Ok((up, self.tree.price(&p)?))
    }

    fn delta(&self, spot_bump_decimal: f64) -> Result<f64> {
        if !spot_bump_decimal.is_finite() || spot_bump_decimal <= 0.0 || spot_bump_decimal >= 1.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "equity tree spot_bump_decimal must be in (0, 1), got {spot_bump_decimal}"
            )));
        }
        let h = self.params.spot * spot_bump_decimal;
        let (up, down) = self.spot_pair(h)?;
        Ok((up - down) / (2.0 * h))
    }

    fn gamma(&self, spot_bump_decimal: f64) -> Result<f64> {
        if !spot_bump_decimal.is_finite() || spot_bump_decimal <= 0.0 || spot_bump_decimal >= 1.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "equity tree spot_bump_decimal must be in (0, 1), got {spot_bump_decimal}"
            )));
        }
        let h = self.params.spot * spot_bump_decimal;
        let (up, down) = self.spot_pair(h)?;
        Ok((up - 2.0 * self.unit_price + down) / (h * h))
    }

    fn vega(&self, inst: &EquityOption, as_of: Date, vol_bump_decimal: f64) -> Result<f64> {
        if !vol_bump_decimal.is_finite() || vol_bump_decimal <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "equity tree vol_bump_decimal must be positive and finite, got {vol_bump_decimal}"
            )));
        }
        let mut p = self.params.clone();
        p.volatility += vol_bump_decimal;
        let up_vol = p.volatility;
        let up = if self.params.volatility == 0.0 {
            PreparedEquityTree::new(inst, as_of, false)?.price(&p)?
        } else {
            self.tree.price(&p)?
        };
        let (down_vol, down) = if self.params.volatility > vol_bump_decimal {
            p.volatility = self.params.volatility - vol_bump_decimal;
            (p.volatility, self.tree.price(&p)?)
        } else if self.params.volatility == 0.0 {
            (self.params.volatility, self.unit_price)
        } else {
            return Err(finstack_quant_core::Error::Validation(format!(
                "equity tree vega requires volatility ({}) > vol_bump_decimal ({vol_bump_decimal}) for a central difference",
                self.params.volatility
            )));
        };
        Ok((up - down) / (up_vol - down_vol) * 0.01)
    }

    fn rho(&self, rate_bump_decimal: f64) -> Result<f64> {
        if !rate_bump_decimal.is_finite() || rate_bump_decimal <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "equity tree rate_bump_bp must be positive and finite, got {}",
                rate_bump_decimal * 1e4
            )));
        }
        let mut p = self.params.clone();
        p.rate += rate_bump_decimal;
        let up = self.tree.price(&p)?;
        p.rate = self.params.rate - rate_bump_decimal;
        let down = self.tree.price(&p)?;
        Ok((up - down) / (2.0 * rate_bump_decimal) * 1e-4)
    }

    fn theta(
        &self,
        inst: &EquityOption,
        as_of: Date,
        theta_period: finstack_quant_core::dates::Tenor,
    ) -> Result<f64> {
        let rolled =
            finstack_quant_valuations_core::metrics::sensitivities::theta::calculate_theta_date(
                as_of,
                theta_period,
                None,
            )?;
        if rolled > inst.expiry {
            return Err(finstack_quant_core::Error::Validation(format!(
                "equity tree theta roll ({rolled}) exceeds option expiry ({})",
                inst.expiry
            )));
        }
        let cash: f64 = future_discrete_dividends(inst, as_of)
            .filter(|event| event.get_ex_date() <= rolled)
            .map(|event| event.get_amount().amount())
            .sum();
        let market = OptionMarketParams {
            spot: self.params.spot - cash,
            time_to_expiry: inst.day_count.year_fraction(
                rolled,
                inst.expiry,
                DayCountContext::default(),
            )?,
            ..self.params
        };
        let pv = if rolled == inst.expiry {
            market.option_type.intrinsic(market.spot, market.strike)
        } else {
            PreparedEquityTree::new(inst, rolled, market.volatility == 0.0)?.price(&market)?
        };
        Ok(pv - self.unit_price)
    }
}

/// Registry pricer for European equity options using Black–Scholes–Merton.
///
/// Registered under [`ModelKey::BlackScholes`](finstack_quant_valuations_core::pricer::ModelKey::BlackScholes).
/// American and Bermudan options are rejected here and routed through
/// [`EquityOptionTreePricer`] under `ModelKey::Tree`.
pub(crate) struct SimpleEquityOptionBlackScholesPricer;

impl finstack_quant_valuations_core::pricer::Pricer for SimpleEquityOptionBlackScholesPricer {
    fn key(&self) -> finstack_quant_valuations_core::pricer::PricerKey {
        finstack_quant_valuations_core::pricer::PricerKey::new(
            finstack_quant_valuations_core::pricer::InstrumentType::EquityOption,
            finstack_quant_valuations_core::pricer::ModelKey::BlackScholes,
        )
    }

    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        self.price_for_metrics_dyn(instrument, market, as_of, &[])
    }

    #[tracing::instrument(
        name = "equity_option.black_scholes.price_dyn",
        level = "debug",
        skip(self, instrument, market, metrics),
        fields(pricer = ?self.key(), inst_id = %instrument.id(), as_of = %as_of),
        err,
    )]
    fn price_for_metrics_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
        metrics: &[MetricId],
    ) -> std::result::Result<ValuationResult, PricingError> {
        let option = expect_inst::<EquityOption>(
            instrument,
            finstack_quant_valuations_core::pricer::InstrumentType::EquityOption,
        )?;
        if option.exercise_style != ExerciseStyle::European {
            return Err(PricingError::model_failure_with_context(
                format!(
                    "black_scholes supports European EquityOption exercise only; got {:?} (use model 'tree')",
                    option.exercise_style
                ),
                finstack_quant_valuations_core::pricer::PricingErrorContext::from_instrument(
                    option,
                )
                .model(self.key().model),
            ));
        }
        let (pv, seed) =
            price_with_seed(option, market, as_of, !metrics.is_empty()).map_err(|e| {
                PricingError::model_failure_with_context(
                    e.to_string(),
                    finstack_quant_valuations_core::pricer::PricingErrorContext::from_instrument(
                        option,
                    )
                    .model(self.key().model),
                )
            })?;
        let mut result = ValuationResult::stamped(option.id(), as_of, pv);
        if !metrics.is_empty()
            && let Some(ValuationSeed::European(european)) = seed
        {
            result = result.with_metric_seed(Arc::new(european));
        }
        Ok(result)
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let option = expect_inst::<EquityOption>(
            instrument,
            finstack_quant_valuations_core::pricer::InstrumentType::EquityOption,
        )?;
        if option.exercise_style != ExerciseStyle::European {
            return Err(PricingError::model_failure_with_context(
                format!(
                    "black_scholes supports European EquityOption exercise only; got {:?} (use model 'tree')",
                    option.exercise_style
                ),
                finstack_quant_valuations_core::pricer::PricingErrorContext::from_instrument(
                    option,
                )
                .model(self.key().model),
            ));
        }
        let raw = compute_pv_raw(option, market, as_of).map_err(|e| {
            PricingError::model_failure_with_context(
                e.to_string(),
                finstack_quant_valuations_core::pricer::PricingErrorContext::from_instrument(
                    option,
                )
                .model(self.key().model),
            )
        })?;
        Ok((raw, option.currency))
    }
}

/// Registry pricer for American and Bermudan equity options on a binomial tree.
///
/// Registered under [`ModelKey::Tree`](finstack_quant_valuations_core::pricer::ModelKey::Tree).
/// Selects Leisen–Reimer or CRR construction via
/// `instrument_pricing_overrides.model_config.lattice_method`.
pub(crate) struct EquityOptionTreePricer;

impl finstack_quant_valuations_core::pricer::Pricer for EquityOptionTreePricer {
    fn key(&self) -> finstack_quant_valuations_core::pricer::PricerKey {
        finstack_quant_valuations_core::pricer::PricerKey::new(
            finstack_quant_valuations_core::pricer::InstrumentType::EquityOption,
            finstack_quant_valuations_core::pricer::ModelKey::Tree,
        )
    }

    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        self.price_for_metrics_dyn(instrument, market, as_of, &[])
    }

    #[tracing::instrument(
        name = "equity_option.tree.price_dyn",
        level = "debug",
        skip(self, instrument, market, metrics),
        fields(pricer = ?self.key(), inst_id = %instrument.id(), as_of = %as_of),
        err,
    )]
    fn price_for_metrics_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
        metrics: &[MetricId],
    ) -> std::result::Result<ValuationResult, PricingError> {
        let option = expect_inst::<EquityOption>(
            instrument,
            finstack_quant_valuations_core::pricer::InstrumentType::EquityOption,
        )?;
        if !matches!(
            option.exercise_style,
            ExerciseStyle::American | ExerciseStyle::Bermudan
        ) {
            return Err(PricingError::model_failure_with_context(
                format!(
                    "tree supports American and Bermudan EquityOption exercise only; got {:?} (use model 'black_scholes')",
                    option.exercise_style
                ),
                finstack_quant_valuations_core::pricer::PricingErrorContext::from_instrument(
                    option,
                )
                .model(self.key().model),
            ));
        }
        let (pv, seed) =
            price_with_seed(option, market, as_of, !metrics.is_empty()).map_err(|e| {
                PricingError::model_failure_with_context(
                    e.to_string(),
                    finstack_quant_valuations_core::pricer::PricingErrorContext::from_instrument(
                        option,
                    )
                    .model(self.key().model),
                )
            })?;
        let mut result = ValuationResult::stamped(option.id(), as_of, pv);
        if !metrics.is_empty()
            && let Some(ValuationSeed::Tree(tree)) = seed
        {
            result = result.with_metric_seed(Arc::new(tree));
        }
        Ok(result)
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let option = expect_inst::<EquityOption>(
            instrument,
            finstack_quant_valuations_core::pricer::InstrumentType::EquityOption,
        )?;
        if !matches!(
            option.exercise_style,
            ExerciseStyle::American | ExerciseStyle::Bermudan
        ) {
            return Err(PricingError::model_failure_with_context(
                format!(
                    "tree supports American and Bermudan EquityOption exercise only; got {:?} (use model 'black_scholes')",
                    option.exercise_style
                ),
                finstack_quant_valuations_core::pricer::PricingErrorContext::from_instrument(
                    option,
                )
                .model(self.key().model),
            ));
        }
        let raw = compute_pv_raw(option, market, as_of).map_err(|e| {
            PricingError::model_failure_with_context(
                e.to_string(),
                finstack_quant_valuations_core::pricer::PricingErrorContext::from_instrument(
                    option,
                )
                .model(self.key().model),
            )
        })?;
        Ok((raw, option.currency))
    }
}
