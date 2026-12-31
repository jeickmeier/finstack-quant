//! SVI (Stochastic Volatility Inspired) surface calibration target.
//!
//! Calibrates a volatility surface using the SVI parameterization per expiry,
//! then interpolates across expiries to build a full grid surface.
//!
//! # Cross-expiry interpolation
//!
//! At each requested cash strike, evaluate the adjacent fits at their respective
//! forwards and linearly interpolate total variance in expiry. The caller
//! elects whether materialization beyond the fitted expiries fails or uses
//! the nearest slice's total variance.
//!
//! The delivered grid uses the global forward-aware surface checks, whose
//! violations follow the global Warn/Error policy. Each fitted slice must
//! separately pass the model's mandatory density gate before materialization,
//! including at the observed and requested strikes.

use crate::CalibrationReport;
use crate::api::schema::FittedExpiryExtrapolation;
use crate::api::schema::SviSurfaceParams;
use crate::config::CalibrationConfig;
use crate::constants::OrderedF64;
use crate::quotes::MarketQuote;
use crate::quotes::VolQuote;
use crate::targets::setup::{
    extract_equity_option_quotes, interpolate_total_variance, optimizer_smile,
    resolve_equity_forward_inputs, resolve_equity_spot, surface_quote_residuals,
};
use crate::validation::attach_validation_result;
use finstack_quant_core::Result;
use finstack_quant_core::dates::{
    DayCount, DayCountContext, DayCountContextState, VolatilityClock,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{
    VolGridOpts, VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use std::collections::BTreeMap;

use crate::validation::surfaces::{surface_violations, violations_result};

/// Calibrate an SVI volatility surface from option vol quotes.
///
/// Groups quotes by expiry, calibrates SVI parameters per expiry slice,
/// and materializes total variance onto the requested expiry and strike grid.
pub(crate) fn solve(
    params: &SviSurfaceParams,
    quotes: &[MarketQuote],
    context: &MarketContext,
    global_config: &CalibrationConfig,
) -> Result<(VolSurface, CalibrationReport)> {
    if params.target_expiries.is_empty() || params.target_strikes.is_empty() {
        return Err(finstack_quant_core::Error::Input(
            finstack_quant_core::InputError::TooFewPoints,
        ));
    }
    let option_quotes = extract_equity_option_quotes(quotes, &params.underlying_ticker)?;
    let spot = resolve_equity_spot(params.spot_override, &params.underlying_ticker, context)?;
    finstack_quant_core::validation::validate_f64_positive(spot.amount, "SVI spot")?;

    let discount = params
        .discount_curve_id
        .as_ref()
        .map(|curve_id| context.get_discounting(curve_id))
        .transpose()?;

    let zero_rate_yield = if discount.is_none() {
        let value = super::setup::resolve_continuous_dividend_yield(
            &params.underlying_ticker,
            params.dividend_yield_override,
            context,
            "SVI",
        )?
        .ok_or_else(|| {
            finstack_quant_core::Error::Input(finstack_quant_core::InputError::NotFound {
                id: format!(
                    "explicit dividend yield for equity '{}' without a discount curve",
                    params.underlying_ticker
                ),
            })
        })?;
        Some(value)
    } else {
        None
    };
    let forward_inputs = discount
        .as_ref()
        .map(|discount| {
            resolve_equity_forward_inputs(
                &params.underlying_ticker,
                params.base_date,
                spot,
                params.dividend_yield_override,
                discount.as_ref(),
                context,
            )
        })
        .transpose()?;
    let forward_fn = |t: f64| {
        if let (Some(discount), Some(inputs)) = (&discount, &forward_inputs) {
            inputs.forward(discount.as_ref(), t)
        } else {
            let dividend_yield = zero_rate_yield.ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "SVI equity carry resolution is incomplete".to_string(),
                )
            })?;
            let forward = spot.amount * (-dividend_yield * t).exp();
            finstack_quant_core::validation::validate_f64_positive(forward, "SVI forward")?;
            Ok(forward)
        }
    };

    let mut quotes_by_expiry: BTreeMap<OrderedF64, Vec<(f64, f64)>> = BTreeMap::new();
    for quote in option_quotes {
        if let VolQuote::OptionVol {
            expiry,
            strike,
            vol,
            ..
        } = quote
        {
            let t = DayCount::Act365F.year_fraction(
                params.base_date,
                *expiry,
                DayCountContext::default(),
            )?;
            finstack_quant_core::validation::validate_f64_positive(*strike, "SVI quote strike")?;
            finstack_quant_core::validation::validate_f64_positive(*vol, "SVI quote vol")?;
            if t > 0.0 {
                quotes_by_expiry
                    .entry(t.into())
                    .or_default()
                    .push((*strike, *vol));
            }
        }
    }

    if quotes_by_expiry.is_empty() {
        return Err(finstack_quant_core::Error::Input(
            finstack_quant_core::InputError::TooFewPoints,
        ));
    }

    let mut params_by_expiry = BTreeMap::new();
    let mut solver_iterations = 0;
    let mut fitted_slices = Vec::new();

    for (&expiry_key, expiry_quotes) in &quotes_by_expiry {
        let (strikes, vols) = optimizer_smile(expiry_quotes);
        if strikes.len() < 5 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "SVI surface calibration requires at least 5 distinct strikes per expiry; got {} at t={:.6}",
                strikes.len(),
                expiry_key.into_inner()
            )));
        }

        let expiry = expiry_key.into_inner();
        let forward = forward_fn(expiry)?;
        finstack_quant_core::validation::validate_f64_positive(forward, "SVI forward")?;

        let fit = finstack_quant_models::volatility::svi::calibrate_svi(
            &strikes,
            &vols,
            forward,
            expiry,
            params.slice_vol_tolerance,
            &params.fit_controls,
        )?;
        let iterations = fit.iterations;
        let svi_params = fit.parameters;
        // The optimum uses one observation per strike. Every authored
        // companion still has to agree with the fitted slice in native units.
        let mut max_abs_quote_error = fit.max_abs_error;
        for &(strike, observed) in expiry_quotes {
            let error = evaluate_svi_model_vol(&svi_params, expiry, strike, forward)? - observed;
            max_abs_quote_error = max_abs_quote_error.max(error.abs());
            if error.abs() > params.slice_vol_tolerance {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "SVI fitted-slice annual volatility error {error} at strike {strike} exceeds {}",
                    params.slice_vol_tolerance
                )));
            }
        }
        solver_iterations += iterations;
        fitted_slices.push(crate::report::FittedSlice {
            expiry,
            max_abs_quote_error,
            parameters: crate::report::FittedSliceParameters::Svi(Box::new(fit)),
            iterations,
        });

        params_by_expiry.insert(expiry_key, svi_params);
    }

    let mut grid = Vec::with_capacity(params.target_expiries.len() * params.target_strikes.len());
    for &target_expiry in &params.target_expiries {
        let forward = forward_fn(target_expiry)?;
        finstack_quant_core::validation::validate_f64_positive(forward, "SVI forward")?;
        for &target_strike in &params.target_strikes {
            let vol = interpolate_svi_vol(
                target_expiry,
                target_strike,
                &forward_fn,
                &params_by_expiry,
                params.expiry_extrapolation,
            )?;
            if !vol.is_finite() || vol <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "SVI surface produced invalid implied vol at t={target_expiry:.6}, strike={target_strike:.6}",
                )));
            }
            grid.push(vol);
        }
    }

    let surface = VolSurface::from_grid(
        &params.vol_surface_id,
        &params.target_expiries,
        &params.target_strikes,
        &grid,
        VolGridOpts {
            secondary_axis: VolSurfaceAxis::Strike,
            quote_type: VolQuoteType::BlackLognormal,
            interpolation_mode: VolInterpolationMode::TotalVariance,
        },
        None,
    )?
    .with_expiry_clock(VolatilityClock::new(
        params.base_date,
        DayCount::Act365F,
        DayCountContextState::default(),
    )?);

    let residuals = surface_quote_residuals(
        &surface,
        quotes,
        &params.underlying_ticker,
        params.base_date,
    )?;

    let target_forwards: Vec<f64> = params
        .target_expiries
        .iter()
        .map(|&t| forward_fn(t))
        .collect::<Result<Vec<_>>>()?;
    let violations = surface_violations(
        &surface,
        &global_config.validation,
        &target_forwards,
        forward_inputs
            .as_ref()
            .is_none_or(|inputs| inputs.has_proportional_carry()),
        &global_config.validation_mode,
    )?;

    let mut report = CalibrationReport::for_type_with_tolerance(
        "svi_surface",
        residuals,
        solver_iterations,
        global_config.vol_surface.validation_tolerance,
    )
    .with_model_version(crate::versions::SVI_SURFACE)
    .with_solver_method(crate::report::SolverMethod::PerSliceLeastSquares)
    .with_residual_units(crate::report::ResidualUnits::QuotedVolatility)
    .with_fitted_slices(fitted_slices);
    report.update_metadata(
        "expiry_extrapolation_policy",
        finstack_quant_core::wire::serde_label(&params.expiry_extrapolation)?,
    );
    report.update_metadata(
        "slice_vol_tolerance",
        params.slice_vol_tolerance.to_string(),
    );
    report.update_solver_config(
        global_config
            .solver
            .clone()
            .with_tolerance(params.fit_controls.residual_tolerance)
            .with_max_iterations(params.fit_controls.max_iterations),
    );
    report.update_metadata(
        "solver_step_tolerance",
        params.fit_controls.step_tolerance.to_string(),
    );

    let report = attach_validation_result(report, violations_result(violations), global_config);

    Ok((surface, report))
}

/// Evaluate one calibrated SVI slice without allowing NaN sentinel residuals.
fn evaluate_svi_model_vol(
    params: &finstack_quant_models::volatility::svi::SviParams,
    expiry: f64,
    strike: f64,
    forward: f64,
) -> Result<f64> {
    let log_moneyness = finstack_quant_core::math::stable_positive_log_ratio(strike, forward)?;
    params.implied_vol(log_moneyness, expiry).map_err(|source| {
        finstack_quant_core::Error::Calibration {
            message: format!(
                "SVI implied-vol evaluation failed: expiry={expiry:.12}, strike={strike:.12}, \
                 forward={forward:.12}, log_moneyness={log_moneyness:.12}, \
                 params={{a:{:.12},b:{:.12},rho:{:.12},m:{:.12},sigma:{:.12}}}, cause={source}",
                params.a(),
                params.b(),
                params.rho(),
                params.m(),
                params.sigma()
            ),
            category: "svi_evaluation".to_string(),
        }
    })
}

/// Interpolate total variance at a fixed absolute strike, evaluating each SVI
/// slice in its own forward-moneyness coordinate. The caller elects its expiry tail.
fn interpolate_svi_vol(
    target_expiry: f64,
    target_strike: f64,
    forward_fn: &impl Fn(f64) -> Result<f64>,
    params_by_expiry: &BTreeMap<OrderedF64, finstack_quant_models::volatility::svi::SviParams>,
    extrapolation: FittedExpiryExtrapolation,
) -> Result<f64> {
    interpolate_total_variance(
        "SVI",
        target_expiry,
        target_strike,
        params_by_expiry,
        |slice_expiry, slice: &finstack_quant_models::volatility::svi::SviParams| {
            let forward = forward_fn(slice_expiry)?;
            if !forward.is_finite() || forward <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "SVI interpolation: non-positive forward {forward} at T={slice_expiry:.6}"
                )));
            }
            let vol = evaluate_svi_model_vol(slice, slice_expiry, target_strike, forward)?;
            Ok(vol * vol * slice_expiry)
        },
        extrapolation,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::schema::SviSurfaceParams;
    use crate::quotes::MarketQuote;
    use crate::quotes::QuoteId;
    use crate::quotes::VolQuote;
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::types::UnderlyingId;
    use time::Month;

    fn base_date() -> Date {
        Date::from_calendar_date(2025, Month::January, 1).expect("valid date")
    }

    fn base_params() -> SviSurfaceParams {
        SviSurfaceParams {
            expiry_extrapolation: crate::api::schema::FittedExpiryExtrapolation::Error,
            slice_vol_tolerance: 0.005,
            fit_controls: finstack_quant_models::volatility::svi::SviFitControls {
                seed: finstack_quant_models::volatility::svi::SviParams::new(
                    0.04, 0.1, 0., 0., 0.1,
                )
                .expect("interior seed"),
                residual_tolerance: 1e-12,
                step_tolerance: 1e-12,
                max_iterations: 300,
                density_points: vec![-2., -1., -0.5, -0.3, -0.1, 0., 0.1, 0.3, 0.5, 1., 2.],
                density_tolerance: 1e-10,
            },
            vol_surface_id: "SPX-SVI".to_string(),
            base_date: base_date(),
            underlying_ticker: "SPX".to_string(),
            discount_curve_id: None,
            target_expiries: vec![0.5],
            target_strikes: vec![80.0, 90.0, 100.0, 110.0, 120.0],
            spot_override: None,
            dividend_yield_override: None,
        }
    }

    #[test]
    fn svi_evaluation_failure_retains_slice_context_without_nan() {
        let params =
            finstack_quant_models::volatility::svi::SviParams::new(0.04, 0.0, 0.0, 0.0, 0.1)
                .expect("valid SVI fixture");
        let error = evaluate_svi_model_vol(&params, 0.0, 95.0, 100.0)
            .expect_err("nonpositive expiry must fail");
        let finstack_quant_core::Error::Calibration { message, category } = error else {
            unreachable!("invalid expiry should produce a calibration error");
        };
        assert_eq!(category, "svi_evaluation");
        assert!(message.contains("expiry=0.000000000000"));
        assert!(message.contains("strike=95.000000000000"));
        assert!(message.contains("forward=100.000000000000"));
        assert!(message.contains("params={a:0.040000000000"));
    }

    fn sample_quotes() -> Vec<MarketQuote> {
        let expiry = Date::from_calendar_date(2025, Month::July, 2).expect("valid expiry");
        [
            (80.0, 0.30),
            (90.0, 0.24),
            (100.0, 0.20),
            (110.0, 0.22),
            (120.0, 0.27),
        ]
        .into_iter()
        .map(|(strike, vol)| {
            MarketQuote::Vol(VolQuote::OptionVol {
                id: QuoteId::new(format!("SPX-VOL-20250702-{strike}")),
                underlying: UnderlyingId::new("SPX"),
                expiry,
                strike,
                vol,
            })
        })
        .collect()
    }

    #[test]
    fn same_strike_companion_quotes_do_not_identify_five_parameters() {
        let mut quotes = sample_quotes()[0..3].to_vec();
        for (i, quote) in quotes.clone().into_iter().take(2).enumerate() {
            if let MarketQuote::Vol(VolQuote::OptionVol {
                underlying,
                expiry,
                strike,
                vol,
                ..
            }) = quote
            {
                quotes.push(MarketQuote::Vol(VolQuote::OptionVol {
                    id: QuoteId::new(format!("companion-{i}")),
                    underlying,
                    expiry,
                    strike,
                    vol,
                }));
            }
        }
        let error = solve(
            &base_params(),
            &quotes,
            &crate::test_support::spx_market(),
            &CalibrationConfig::default(),
        )
        .expect_err("only three independent strikes");
        assert!(error.to_string().contains("5 distinct strikes"));
    }

    #[test]
    fn same_strike_companion_quotes_both_reprice_after_the_fit() {
        // Raw SVI total variance a=.02,b=.1,rho=-.2,m=0,sigma=.1.
        // Distinct ACT/365F expiries and a flat 100 forward.
        let mut params = base_params();
        params.target_expiries = vec![0.4986301369863014, 0.9972602739726028];
        let mut quotes = Vec::new();
        for (days, expiry, row) in [
            (
                182,
                time::macros::date!(2025 - 07 - 02),
                [
                    0.3132087819779628,
                    0.2710497332066094,
                    0.2452852118755535,
                    0.252966213923486,
                    0.2729473594654312,
                ],
            ),
            (
                364,
                time::macros::date!(2025 - 12 - 31),
                [
                    0.2214720536637964,
                    0.19166110438919803,
                    0.17344283664198296,
                    0.17887412527638377,
                    0.19300292878496858,
                ],
            ),
        ] {
            for (&strike, vol) in params.target_strikes.iter().zip(row) {
                quotes.push(MarketQuote::Vol(VolQuote::OptionVol {
                    id: QuoteId::new(format!("quote-{days}-{strike}")),
                    underlying: UnderlyingId::new("SPX"),
                    expiry,
                    strike,
                    vol,
                }));
            }
        }
        let companion = |vol| {
            MarketQuote::Vol(VolQuote::OptionVol {
                id: QuoteId::new("atm-companion"),
                underlying: UnderlyingId::new("SPX"),
                expiry: time::macros::date!(2025 - 07 - 02),
                strike: 100.,
                vol,
            })
        };
        quotes.push(companion(0.2452852118755535));
        let (_, report) = solve(
            &params,
            &quotes,
            &crate::test_support::spx_market(),
            &CalibrationConfig::default(),
        )
        .expect("matching companion quote");
        assert!(report.success, "{report:?}");
        for id in ["quote-182-100", "atm-companion", "quote-364-100"] {
            assert!(report.residuals[id].abs() <= 1e-6);
        }
        assert_eq!(report.residuals.len(), quotes.len());
        // The companion is five absolute volatility basis points above
        // the original 182-day quote, inside both acceptance limits. Allow
        // the same 1e-6 annual quote error as the original replay above.
        *quotes.last_mut().expect("companion") = companion(0.2457852118755535);
        let (_, differing) = solve(
            &params,
            &quotes,
            &crate::test_support::spx_market(),
            &CalibrationConfig::default(),
        )
        .expect("admissible distinct companion");
        assert!(differing.success, "{differing:?}");
        assert!((differing.fitted_slices[0].max_abs_quote_error - 0.0005).abs() <= 1e-6);
        assert!(differing.fitted_slices[1].max_abs_quote_error <= 1e-6);
        *quotes.last_mut().expect("companion") = companion(0.29528521187555345);
        let error = solve(
            &params,
            &quotes,
            &crate::test_support::spx_market(),
            &CalibrationConfig::default(),
        )
        .expect_err("mismatched companion quote");
        assert!(
            error
                .to_string()
                .contains("fitted-slice annual volatility error"),
            "{error}"
        );
    }

    #[test]
    fn unquoted_front_expiry_requires_the_elected_tail() {
        use finstack_quant_models::volatility::svi::SviParams;
        let slices = [(
            OrderedF64::from(0.5),
            SviParams::new(0.02, 0.0, 0.0, 0.0, 0.1).expect("flat slice"),
        )]
        .into();
        let weekly = 0.019178082191780823;
        assert!(
            interpolate_svi_vol(
                weekly,
                100.0,
                &|_| Ok(100.0),
                &slices,
                FittedExpiryExtrapolation::Error
            )
            .is_err()
        );
        let vol = interpolate_svi_vol(
            weekly,
            100.0,
            &|_| Ok(100.0),
            &slices,
            FittedExpiryExtrapolation::FlatTotalVariance,
        )
        .expect("explicit flat total variance");
        assert!((vol - 1.0212037714663724).abs() < 1e-14);
    }

    #[test]
    fn solve_rejects_non_positive_quote_strike() {
        let mut quotes = sample_quotes();
        quotes[0] = MarketQuote::Vol(VolQuote::OptionVol {
            id: QuoteId::new("SPX-VOL-20250702-0"),
            underlying: UnderlyingId::new("SPX"),
            expiry: Date::from_calendar_date(2025, Month::July, 2).expect("valid expiry"),
            strike: 0.0,
            vol: 0.30,
        });

        let err = solve(
            &base_params(),
            &quotes,
            &crate::test_support::spx_market(),
            &CalibrationConfig::default(),
        )
        .expect_err("non-positive quote strikes should fail");
        assert!(err.to_string().to_lowercase().contains("strike"));
    }

    /// `interpolate_svi_vol` must do Gatheral total-variance
    /// interpolation, not parameter-space linear interpolation. Two slices
    /// at T1=0.5, T2=1.0 with identical ATM total variance (w=0.04) must
    /// yield σ(k=0, T=0.75) consistent with `√(w/T) = √(0.04/0.75)`, not
    /// the parameter-averaged value which would differ whenever `a`, `b`,
    /// or `σ` of the slices disagree.
    #[test]
    fn interpolate_svi_vol_matches_gatheral_total_variance() {
        use finstack_quant_models::volatility::svi::SviParams;

        // Two distinct SVI slices with w_ATM = 0.04 each:
        //   Slice A at T=0.5: σ_ATM = √(0.04 / 0.5) ≈ 0.2828
        //   Slice B at T=1.0: σ_ATM = √(0.04 / 1.0) = 0.2
        // a=0.04, b=0 collapses each slice's total variance to `a` (flat).
        // The two slices agree on w(k=0) = 0.04 but have wildly different
        // implied-vol numbers, precisely the case where parameter-linear
        // interpolation would produce the wrong answer.
        let slice_a = SviParams::new(0.04, 0.0, 0.0, 0.0, 0.10).expect("valid SVI fixture");
        let slice_b = SviParams::new(0.04, 0.0, 0.0, 0.0, 0.10).expect("valid SVI fixture");
        let mut by_expiry: BTreeMap<OrderedF64, SviParams> = BTreeMap::new();
        by_expiry.insert(OrderedF64::from(0.5), slice_a);
        by_expiry.insert(OrderedF64::from(1.0), slice_b);

        // Flat forward F = 100 ⇒ ATM strike K = 100 maps to k = 0 on
        // every slice, so the per-slice forward-moneyness recomputation is
        // a no-op here and the assertion still pins the Gatheral value.
        let forward_fn = |_t: f64| Ok(100.0);
        let vol = interpolate_svi_vol(
            0.75,
            100.0,
            &forward_fn,
            &by_expiry,
            FittedExpiryExtrapolation::Error,
        )
        .expect("interpolation ok");
        let expected = 0.23094010767585033;
        assert!(
            (vol - expected).abs() < 1e-9,
            "σ(T=0.75) = {vol:.9}, expected √(w/T) = {expected:.9}"
        );
    }

    /// Calendar-spread no-arbitrage (`∂w/∂T ≥ 0` at a fixed *absolute*
    /// strike) must hold for the cross-expiry interpolation even when the
    /// discount curve is non-flat and the smile genuinely depends on `k`
    /// (`b > 0`).
    ///
    /// # The defect this guards (M11)
    ///
    /// Each SVI slice is fitted in its OWN forward-moneyness coordinate
    /// `kᵢ = ln(K / F(Tᵢ))`. The pre-fix `interpolate_svi_vol` evaluated
    /// every bracketing slice at a SINGLE `k` derived from the target
    /// expiry's forward, so with a non-flat curve (`F(T₁) ≠ F(T₂) ≠ …`)
    /// the two slices were compared at *different absolute strikes*. The
    /// resulting interpolated total variance can DECREASE in `T` at a fixed
    /// absolute strike — a calendar-spread arbitrage.
    ///
    #[test]
    fn interpolate_svi_vol_preserves_calendar_monotonicity() {
        use finstack_quant_models::volatility::svi::SviParams;

        // Three SVI slices, each calibrated in its own forward-moneyness.
        // b > 0 ⇒ total variance genuinely depends on k. Parameters are
        // arbitrage-valid (SviParams::validate) and the slices are
        // calendar-monotone at every fixed absolute strike on the test grid.
        let t1 = 0.5_f64;
        let t2 = 1.5_f64;
        let t3 = 3.0_f64;
        let slice_1 = SviParams::new(0.015, 0.50, 0.6, 0.20, 0.10).expect("valid SVI fixture");
        let slice_2 = SviParams::new(0.060, 0.525, 0.6, 0.08, 0.10).expect("valid SVI fixture");
        let slice_3 = SviParams::new(0.180, 0.55, 0.6, 0.0, 0.10).expect("valid SVI fixture");
        slice_1.validate().expect("slice 1 arbitrage-valid");
        slice_2.validate().expect("slice 2 arbitrage-valid");
        slice_3.validate().expect("slice 3 arbitrage-valid");

        let mut by_expiry: BTreeMap<OrderedF64, SviParams> = BTreeMap::new();
        by_expiry.insert(OrderedF64::from(t1), slice_1);
        by_expiry.insert(OrderedF64::from(t2), slice_2);
        by_expiry.insert(OrderedF64::from(t3), slice_3);

        // Non-flat discount curve: zero rate rises with T, so the forward
        // F(T) = S·exp(r(T)·T) is genuinely T-dependent and F(T₁) ≠ F(T₂).
        // Independent annual vols for T=.50 through 3.00 in .05 steps,
        // then strikes 80,95,103,115,135. F(t)=100 exp(.01t+.09t²).
        // Raw Gatheral SVI evaluated at log(K/F) on each slice.
        // Linear interpolation of total variance at each fixed strike.
        let forwards: BTreeMap<OrderedF64, f64> = [
            (OrderedF64::from(0.5), 102.78816151072527),
            (OrderedF64::from(1.5), 124.2965429507731),
            (OrderedF64::from(3.0), 231.6366976781092),
        ]
        .into();
        let forward_fn = |t: f64| Ok(forwards[&OrderedF64::from(t)]);

        let rows: Vec<[f64; 6]> =
            serde_json::from_str(include_str!("../../tests/fixtures/svi_calendar.json"))
                .expect("calendar grid");
        assert_eq!(rows.len(), 51);
        for [t, a, b, c, d, e] in rows {
            for (strike, expected) in [(80., a), (95., b), (103., c), (115., d), (135., e)] {
                let vol = interpolate_svi_vol(
                    t,
                    strike,
                    &forward_fn,
                    &by_expiry,
                    FittedExpiryExtrapolation::Error,
                )
                .expect("interpolated vol");
                assert!(
                    (vol - expected).abs() < 1e-12,
                    "{t} {strike}: {vol} vs {expected}"
                );
            }
        }
    }

    /// Item 9: `report.success` must reflect `report.validation_passed`. An SVI surface
    /// that fails the post-fit calendar-spread / butterfly arbitrage checks must not be
    /// reported as a successful calibration.
    ///
    /// The fixture supplies two expiry slices where the longer-dated slice (T≈0.75y)
    /// has uniformly *lower* implied vols than the shorter one (T≈0.25y). Each slice
    /// fits arbitrage-free in isolation (so `calibrate_svi` succeeds per slice), but the
    /// assembled surface has total variance that *decreases* with expiry — a calendar
    /// arbitrage. Pre-fix the surface validators ran in lenient mode (only warned, so
    /// `validation_passed` stayed `true`) and `success` was hard-coded `true`; post-fix
    /// the strict validators flag the violation and `success` follows `validation_passed`
    /// to `false`. `solve` must still return `Ok` (a failed *report*, not an aborted
    /// calibration).
    #[test]
    fn item9_arbitrageable_svi_surface_is_not_reported_successful() {
        let e1 = Date::from_calendar_date(2025, Month::April, 1).expect("e1");
        let e2 = Date::from_calendar_date(2026, Month::January, 1).expect("e2");
        let smile_short = [
            (80.0, 0.55),
            (90.0, 0.45),
            (100.0, 0.40),
            (110.0, 0.44),
            (120.0, 0.52),
        ];
        // Longer-dated vols are far lower -> σ²·T decreases with T -> calendar arbitrage.
        let smile_long = [
            (80.0, 0.16),
            (90.0, 0.13),
            (100.0, 0.11),
            (110.0, 0.13),
            (120.0, 0.15),
        ];

        let mut quotes = Vec::new();
        for (strike, vol) in smile_short {
            quotes.push(MarketQuote::Vol(VolQuote::OptionVol {
                id: QuoteId::new(format!("E1-{strike}")),
                underlying: UnderlyingId::new("SPX"),
                expiry: e1,
                strike,
                vol,
            }));
        }
        for (strike, vol) in smile_long {
            quotes.push(MarketQuote::Vol(VolQuote::OptionVol {
                id: QuoteId::new(format!("E2-{strike}")),
                underlying: UnderlyingId::new("SPX"),
                expiry: e2,
                strike,
                vol,
            }));
        }

        let mut p = base_params();
        p.target_expiries = vec![90.0 / 365.0, 1.0];

        let (_surface, report) = solve(
            &p,
            &quotes,
            &crate::test_support::spx_market(),
            &CalibrationConfig::default(),
        )
        .expect("solve must still return Ok — a failed report, not an aborted calibration");

        assert!(
            !report.validation_passed,
            "an arbitrageable SVI surface must fail validation"
        );
        assert!(
            !report.success,
            "Item 9: `success` must reflect `validation_passed` — an arbitrageable \
             surface must NOT report success (validation_error: {:?})",
            report.validation_error,
        );
        assert!(
            report
                .validation_error
                .as_deref()
                .is_some_and(|e| e.contains("arbitrage")),
            "validation_error should describe the arbitrage violation: {:?}",
            report.validation_error,
        );
    }

    #[test]
    fn solve_rejects_non_positive_spot_override() {
        let mut params = base_params();
        params.spot_override = Some(0.0);

        let err = solve(
            &params,
            &sample_quotes(),
            &MarketContext::new(),
            &CalibrationConfig::default(),
        )
        .expect_err("non-positive spot override should fail");
        assert!(err.to_string().to_lowercase().contains("spot"));
    }
}
