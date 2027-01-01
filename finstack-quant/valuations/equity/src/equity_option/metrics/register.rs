//! Metric registration and calculators.

use super::pde_grid::spot_greeks;
use crate::equity_option::EquityOption;
use finstack_quant_core::Result;
use finstack_quant_valuations_core::metrics::MetricCalculator;
use finstack_quant_valuations_core::metrics::bump_scalar_price;
use finstack_quant_valuations_core::metrics::sensitivities::bump_config;
use finstack_quant_valuations_core::metrics::{MetricContext, MetricRegistry};

/// Relative spot bump shared by the charm, speed and color stencils.
///
/// Uses the resolved fixed spot bump from the stamped `Standard` risk
/// profile (`valuations.sensitivities.v1` layered with
/// `metric_pricing_overrides.bump_config`). Implicit adaptive bump scaling has
/// been removed per Decision #6 Option B.
pub(super) fn spot_bump_decimal(
    context: &MetricContext,
    _option: &EquityOption,
    _spot: f64,
) -> finstack_quant_core::Result<f64> {
    Ok(bump_config::resolve(context)?.spot_bump_decimal)
}

/// Register equity option metrics with the registry.
pub(crate) fn register_equity_option_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::pricer::InstrumentType;

    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::EquityOption,
        metrics: [
            (Delta, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::equity_option::EquityOption>::delta()),
            (Gamma, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::equity_option::EquityOption>::gamma()),
            (Vega, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::equity_option::EquityOption>::vega()),
            (BucketedVega, crate::vega::KeyRateVega::default()),
            (Dv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_combined())),
            (BucketedDv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::triangular_key_rate())),
            (Theta, EquityThetaCalculator),
            (Rho, finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<crate::equity_option::EquityOption>::rho()),
            (ImpliedVol, ImpliedVolCalculator),
            (Vanna, EquitySecondOrderGreek::Vanna),
            (Volga, EquitySecondOrderGreek::Volga),
            (Charm, super::spot_greek_decay::CharmCalculator),
            (Color, super::spot_greek_decay::ColorCalculator),
            (Speed, SpeedCalculator),
            // Custom metric: Dividend risk (dividend yield sensitivity per 1bp)
            (Dividend01, super::dividend_risk::DividendRiskCalculator),
            (CrossGammaSpotVol, super::pde_grid::CrossGammaCalculator),
        ]
    }
    Ok(())
}

struct EquityThetaCalculator;

impl MetricCalculator for EquityThetaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let model = context
            .pricing_model()
            .unwrap_or_else(|| context.instrument.default_model());
        if super::selected_model::is_stochastic_vol_model(model) {
            return super::selected_model::selected_equity_theta(context);
        }
        finstack_quant_valuations_core::metrics::sensitivities::option_greeks::OptionGreekCalculator::<
            crate::equity_option::EquityOption,
        >::theta()
        .calculate(context)
    }
}

enum EquitySecondOrderGreek {
    Vanna,
    Volga,
}

impl MetricCalculator for EquitySecondOrderGreek {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        use finstack_quant_models::types::ExerciseStyle;
        use finstack_quant_valuations_core::instruments::OptionGreekKind;
        use finstack_quant_valuations_core::pricer::ModelKey;

        let kind = match self {
            Self::Vanna => OptionGreekKind::Vanna,
            Self::Volga => OptionGreekKind::Volga,
        };
        let option: &EquityOption = context.instrument_as()?;
        if option
            .exercise
            .as_ref()
            .is_some_and(|exercise| exercise.date <= context.as_of)
        {
            return Ok(0.0);
        }
        if option.exercise_style == ExerciseStyle::European
            && context
                .pricing_model()
                .is_none_or(|m| m == ModelKey::BlackScholes)
        {
            let bumps = bump_config::resolve_greek_bumps(context)?;
            let inst = std::sync::Arc::clone(&context.instrument);
            if let Some(option) = inst.as_any().downcast_ref::<EquityOption>()
                && let Some(value) =
                    crate::equity_option::pricing::compute_european_fd_second_order_ctx(
                        option, context, bumps, kind,
                    )?
            {
                return Ok(value);
            }
        }
        super::selected_model::selected_equity_greek(kind, context)
    }
}

/// Implied volatility calculator for equity options.
///
/// Solves for σ such that model price(σ) equals the observed option premium in
/// `instrument_pricing_overrides.market_quotes.quoted_premium`.
pub(crate) struct ImpliedVolCalculator;

impl MetricCalculator for ImpliedVolCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let option: &EquityOption = context.instrument_as()?;
        let target_price = option
            .instrument_pricing_overrides
            .market_quotes
            .required_quoted_premium()?;
        let controls = context
            .get_metric_pricing_overrides()
            .and_then(|o| o.iv_controls)
            .or(option.metric_pricing_overrides.iv_controls)
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "EquityOption implied_vol requires explicit metric_pricing_overrides.iv_controls"
                        .into(),
                )
            })?;
        option.implied_vol(&context.curves, context.as_of, target_price, &controls)
    }
}

/// Speed calculator for equity options.
///
/// Computes speed (∂³V/∂S³), which measures how gamma changes with spot.
///
/// Speed ≈ (Gamma(S+h) - Gamma(S-h)) / (2h)
///
/// The PDE models read each gamma from its own solved grid. Every other model
/// takes it from reprices at S, S±h and S±2h.
pub(crate) struct SpeedCalculator;

/// Compute Fornberg finite-difference weights for the `m`-th derivative at `x0`
/// on strictly ordered nodes `nodes` (length 5 for Speed).
pub(super) fn fornberg_weights_5(nodes: [f64; 5], x0: f64, order: usize) -> [f64; 5] {
    let mut c = [[0.0_f64; 4]; 5];
    c[0][0] = 1.0;
    let mut c1 = 1.0;
    let mut c4 = nodes[0] - x0;
    for i in 1..5 {
        let mn = i.min(order);
        let mut c2 = 1.0;
        let c5 = c4;
        c4 = nodes[i] - x0;
        for j in 0..i {
            let c3 = nodes[i] - nodes[j];
            c2 *= c3;
            if j == i - 1 {
                for k in (1..=mn).rev() {
                    c[i][k] = c1 * (k as f64 * c[i - 1][k - 1] - c5 * c[i - 1][k]) / c2;
                }
                c[i][0] = -c1 * c5 * c[i - 1][0] / c2;
            }
            for k in (1..=mn).rev() {
                c[j][k] = (c4 * c[j][k] - k as f64 * c[j][k - 1]) / c3;
            }
            c[j][0] = c4 * c[j][0] / c3;
        }
        c1 = c2;
    }
    [
        c[0][order],
        c[1][order],
        c[2][order],
        c[3][order],
        c[4][order],
    ]
}

impl MetricCalculator for SpeedCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let option: &EquityOption = context.instrument_as()?;
        let as_of = context.as_of;

        let t = option.day_count.year_fraction(
            as_of,
            option.expiry,
            finstack_quant_core::dates::DayCountContext::default(),
        )?;
        if t <= 0.0 {
            return Ok(0.0);
        }

        let current_spot =
            finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
                context.curves.get_price(&option.spot_id)?,
                option.currency,
            )?;

        let bump_fraction = spot_bump_decimal(context, option, current_spot)?;
        let spot_bump = current_spot * bump_fraction;

        let up = bump_scalar_price(&context.curves, &option.spot_id, bump_fraction)?;
        let down = bump_scalar_price(&context.curves, &option.spot_id, -bump_fraction)?;
        let s_up =
            finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
                up.get_price(&option.spot_id)?,
                option.currency,
            )?;
        let s_down =
            finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
                down.get_price(&option.spot_id)?,
                option.currency,
            )?;
        if let (Some(up_g), Some(down_g)) = (
            spot_greeks(context, option, &up, as_of)?,
            spot_greeks(context, option, &down, as_of)?,
        ) {
            if !(s_up > current_spot && current_spot > s_down && s_down > 0.0) {
                return Err(finstack_quant_core::Error::Validation(
                    "Speed spot stencil must produce positive strictly ordered represented spots"
                        .into(),
                ));
            }
            return Ok((up_g.gamma - down_g.gamma) / (s_up - s_down));
        }

        let curves_up_up =
            bump_scalar_price(&context.curves, &option.spot_id, 2.0 * bump_fraction)?;
        let curves_down_down =
            bump_scalar_price(&context.curves, &option.spot_id, -2.0 * bump_fraction)?;
        let s_uu =
            finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
                curves_up_up.get_price(&option.spot_id)?,
                option.currency,
            )?;
        let s_dd =
            finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
                curves_down_down.get_price(&option.spot_id)?,
                option.currency,
            )?;
        if !(s_dd > 0.0
            && s_dd < s_down
            && s_down < current_spot
            && current_spot < s_up
            && s_up < s_uu)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Speed 5-node spot stencil must be positive and strictly ordered (got [{s_dd}, {s_down}, {current_spot}, {s_up}, {s_uu}], h={spot_bump})"
            )));
        }

        let base_pv = context.reprice_instrument_raw(option, &context.curves, as_of)?;
        let pv_up_up = context.reprice_instrument_raw(option, &curves_up_up, as_of)?;
        let pv_up = context.reprice_instrument_raw(option, &up, as_of)?;
        let pv_down = context.reprice_instrument_raw(option, &down, as_of)?;
        let pv_down_down = context.reprice_instrument_raw(option, &curves_down_down, as_of)?;

        let weights = fornberg_weights_5([s_dd, s_down, current_spot, s_up, s_uu], current_spot, 3);
        let speed = weights[0] * pv_down_down
            + weights[1] * pv_down
            + weights[2] * base_pv
            + weights[3] * pv_up
            + weights[4] * pv_up_up;
        if !speed.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "Speed computation produced a non-finite value".into(),
            ));
        }
        Ok(speed)
    }
}

#[cfg(test)]
mod tests {
    use super::fornberg_weights_5;

    #[test]
    fn fornberg_five_node_weights_recover_exact_third_derivative() {
        // Record 08 independent check: offsets -2.25, -1, 0, 1.25, 2.6 recover
        // Speed = 18 at z = 0 for P(z) = 2z^4/17 + 3z^3 + 7z^2 + 2z + 11.
        let nodes = [-2.25, -1.0, 0.0, 1.25, 2.6];
        let poly =
            |z: f64| 2.0 * z.powi(4) / 17.0 + 3.0 * z.powi(3) + 7.0 * z.powi(2) + 2.0 * z + 11.0;
        let w = fornberg_weights_5(nodes, 0.0, 3);
        let speed: f64 = w
            .iter()
            .zip(nodes.iter())
            .map(|(wi, &z)| wi * poly(z))
            .sum();
        assert!((speed - 18.0).abs() < 1e-11, "expected 18.0, got {speed}");
    }
}
