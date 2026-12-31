//! Calibration target construction and shared input validation.
//!
use crate::CalibrationReport;
use crate::api::schema::FittedExpiryExtrapolation;
use crate::api::schema::VolSurfaceParams;
use crate::config::CalibrationConfig;
use crate::quotes::MarketQuote;
use crate::quotes::VolQuote;
use crate::targets::setup::{
    extract_equity_option_quotes, interpolate_total_variance, optimizer_smile,
    resolve_equity_forward_inputs, resolve_equity_spot, surface_quote_residuals,
};
use crate::validation::attach_validation_result;
use finstack_quant_core::Result;
use finstack_quant_core::dates::{DayCount, DayCountContextState, VolatilityClock};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{
    VolGridOpts, VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_models::volatility::sabr::{
    SabrCalibrationRequest, SabrCalibrator, SabrParameters,
};
use std::collections::BTreeMap;

use crate::constants::OrderedF64;
use crate::validation::surfaces::{surface_violations, violations_result};

/// Bootstrapper for calibrating option volatility surfaces.
///
/// Calibrates volatility surfaces from option quotes using the SABR model.
/// Groups quotes by expiry, calibrates SABR parameters per expiry, and builds
/// a volatility surface grid.
/// Calibrates an option volatility surface from market quotes.
///
/// Groups option quotes by expiry, calibrates SABR parameters for each
/// expiry, and constructs a volatility surface grid.
///
/// # Arguments
///
/// * `params` - Parameters defining the volatility surface structure
/// * `quotes` - Market quotes containing option volatility quotes
/// * `context` - Market context containing spot prices, discount curves, and dividend yields
/// * `config` - Calibration configuration settings
///
/// # Returns
///
/// A tuple containing the calibrated volatility surface and calibration report.
///
/// # Errors
///
/// Returns an error if insufficient quotes are provided or calibration fails.
/// Returns an error if insufficient quotes are provided or calibration fails.
pub(crate) fn solve(
    params: &VolSurfaceParams,
    quotes: &[MarketQuote],
    context: &MarketContext,
    config: &CalibrationConfig,
) -> Result<(VolSurface, CalibrationReport)> {
    if params.target_expiries.is_empty() {
        return Err(finstack_quant_core::Error::Validation(
            "VolSurfaceParams.target_expiries must not be empty".to_string(),
        ));
    }
    if params.target_strikes.len() < 3 {
        return Err(finstack_quant_core::Error::Validation(
            "VolSurfaceParams.target_strikes must contain at least three points".to_string(),
        ));
    }

    // Use only option quotes for the requested underlying.
    let vol_quotes = extract_equity_option_quotes(quotes, &params.underlying_ticker)?;

    // Group by expiry (year fraction)
    let mut quotes_by_expiry: BTreeMap<OrderedF64, Vec<&VolQuote>> = BTreeMap::new();
    // We need day count for time conversion. Default to Act365F for vol surfaces if not specified.
    let time_day_count = finstack_quant_core::dates::DayCount::Act365F;

    for q in &vol_quotes {
        if let VolQuote::OptionVol { expiry, .. } = q {
            let t = time_day_count.year_fraction(
                params.base_date,
                *expiry,
                finstack_quant_core::dates::DayCountContext::default(),
            )?;
            if t > 0.0 {
                quotes_by_expiry.entry(t.into()).or_default().push(q);
            }
        }
    }

    // Forward function
    // Need spot and dividend yield
    let spot = resolve_equity_spot(params.spot_override, &params.underlying_ticker, context)?;

    let disc_id =
        params
            .discount_curve_id
            .clone()
            .ok_or(finstack_quant_core::Error::Validation(
                "vol calibration requires discount_curve_id".to_string(),
            ))?;
    let discount = context.get_discounting(&disc_id)?;

    let forward_inputs = resolve_equity_forward_inputs(
        &params.underlying_ticker,
        params.base_date,
        spot,
        params.dividend_yield_override,
        discount.as_ref(),
        context,
    )?;
    let forward_fn = |t: f64| forward_inputs.forward(discount.as_ref(), t);

    let mut sabr_params_by_expiry: BTreeMap<OrderedF64, SabrParameters> = BTreeMap::new();
    let mut sabr_winning_starts = Vec::new();
    let mut sabr_winning_iterations = Vec::new();
    let mut sabr_residual_evaluations = Vec::new();
    let mut fit_diagnostics = Vec::new();
    let mut fitted_slices = Vec::new();
    let mut total_iterations = 0;

    for (t_key, expiry_quotes) in &quotes_by_expiry {
        let t = t_key.into_inner();
        let f = forward_fn(t)?;

        let points: Vec<_> = expiry_quotes
            .iter()
            .filter_map(|quote| {
                if let VolQuote::OptionVol { strike, vol, .. } = quote {
                    Some((*strike, *vol))
                } else {
                    None
                }
            })
            .collect();
        let (strikes, vols) = optimizer_smile(&points);

        if strikes.len() < 3 {
            return Err(finstack_quant_core::Error::Calibration {
                message: format!(
                    "SABR calibration failed at t={t:.6}: need at least 3 distinct strikes, got {}",
                    strikes.len()
                ),
                category: "vol_surface".to_string(),
            });
        }

        let outcome = SabrCalibrator::new(params.sabr_controls)?
            .calibrate(&SabrCalibrationRequest {
                forward: f,
                strikes,
                market_vols: vols,
                time_to_expiry: t,
                beta: params.beta,
                convention: finstack_quant_models::volatility::VolatilityConvention::Lognormal,
                shift: None,
                mode: params.sabr_mode,
                max_abs_quote_error: config.vol_surface.validation_tolerance,
                companion_quotes: points.clone(),
            })
            .map_err(|e| finstack_quant_core::Error::Calibration {
                message: format!("SABR calibration failed at t={t:.6}: {e}"),
                category: "vol_surface".to_string(),
            })?;
        for &(strike, observed) in &points {
            let fitted = outcome.parameters.implied_vol(
                f,
                strike,
                t,
                finstack_quant_models::volatility::VolatilityConvention::Lognormal,
            )?;
            if (fitted - observed).abs() > config.vol_surface.validation_tolerance {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "SABR fitted-slice annual volatility at strike {strike} exceeds the quote tolerance at t={t}"
                )));
            }
        }
        total_iterations += outcome.winning_iterations;
        fit_diagnostics.push(
            serde_json::to_string(&outcome)
                .map_err(|e| finstack_quant_core::Error::Internal(e.to_string()))?,
        );
        sabr_winning_starts.push(format!(
            "T={t:.6}:alpha={:.8},nu={:.8},rho={:.8}",
            outcome.winning_start[0], outcome.winning_start[1], outcome.winning_start[2]
        ));
        sabr_winning_iterations.push(format!("T={t:.6}:{}", outcome.winning_iterations));
        sabr_residual_evaluations.push(format!("T={t:.6}:{}", outcome.residual_evaluations));

        let p = outcome.parameters;
        fitted_slices.push(crate::report::FittedSlice {
            expiry: t,
            parameters: crate::report::FittedSliceParameters::Sabr(p.clone()),
            iterations: outcome.winning_iterations,
            max_abs_quote_error: outcome.max_abs_quote_error,
        });
        sabr_params_by_expiry.insert(*t_key, p);
    }

    if sabr_params_by_expiry.is_empty() {
        return Err(finstack_quant_core::Error::Calibration {
            message: "SABR calibration failed: no quoted expiries with t > 0".to_string(),
            category: "vol_surface".to_string(),
        });
    }

    let mut grid = Vec::new();

    for &t in &params.target_expiries {
        for &k in &params.target_strikes {
            let v = interpolate_total_variance_vol(
                t,
                k,
                &forward_fn,
                &sabr_params_by_expiry,
                params.expiry_extrapolation,
            )?;
            grid.push(v);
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
        &config.validation,
        &target_forwards,
        forward_inputs.has_proportional_carry(),
        &config.validation_mode,
    )?;
    let calibrated_expiries: Vec<String> = sabr_params_by_expiry
        .keys()
        .map(|k| format!("{:.6}", k.into_inner()))
        .collect();

    let mut report = CalibrationReport::for_type_with_tolerance(
        "vol_surface",
        residuals,
        total_iterations,
        config.vol_surface.validation_tolerance,
    )
    .with_solver_method(crate::report::SolverMethod::PerSliceLeastSquares)
    .with_residual_units(crate::report::ResidualUnits::QuotedVolatility)
    .with_fitted_slices(fitted_slices);
    report.update_metadata(
        "expiry_extrapolation_policy",
        finstack_quant_core::wire::serde_label(&params.expiry_extrapolation)?,
    );
    report.update_metadata(
        "calibrated_expiry_count",
        sabr_params_by_expiry.len().to_string(),
    );
    if !calibrated_expiries.is_empty() {
        report.update_metadata("calibrated_expiries", calibrated_expiries.join(","));
    }

    report.update_solver_config(
        config
            .solver
            .clone()
            .with_tolerance(params.sabr_controls.residual_tolerance)
            .with_max_iterations(params.sabr_controls.max_iterations),
    );
    report.update_metadata(
        "solver_step_tolerance",
        params.sabr_controls.step_tolerance.to_string(),
    );
    report.update_metadata("sabr_winning_starts", sabr_winning_starts.join(";"));
    report.update_metadata("sabr_winning_iterations", sabr_winning_iterations.join(";"));
    report.update_metadata(
        "sabr_residual_evaluations",
        sabr_residual_evaluations.join(";"),
    );
    report.update_metadata("sabr_fits", format!("[{}]", fit_diagnostics.join(",")));
    report.update_metadata("iteration_basis", "selected_starts");

    let report = attach_validation_result(report, violations_result(violations), config);

    Ok((surface, report))
}

/// Fill one grid cell by interpolating total variance `w = σ²T` in expiry.
///
/// Each neighbouring SABR slice is evaluated at the **absolute** target
/// strike with that slice's own forward and expiry. Beyond the fitted range,
/// the elected tail holds boundary total variance or rejects the target.
fn interpolate_total_variance_vol(
    target_expiry: f64,
    target_strike: f64,
    forward_fn: &impl Fn(f64) -> Result<f64>,
    params: &BTreeMap<OrderedF64, SabrParameters>,
    extrapolation: FittedExpiryExtrapolation,
) -> Result<f64> {
    let slice_total_variance = |slice_expiry: f64, slice_params: &SabrParameters| -> Result<f64> {
        let forward = forward_fn(slice_expiry)?;
        let sigma = slice_params
            .implied_vol(forward, target_strike, slice_expiry, finstack_quant_models::volatility::VolatilityConvention::Lognormal)
            .map_err(|e| finstack_quant_core::Error::Calibration {
                message: format!(
                    "Failed to compute SABR implied vol at t={slice_expiry:.6}, k={target_strike:.6}: {e}"
                ),
                category: "vol_surface".to_string(),
            })?;
        let w = sigma * sigma * slice_expiry;
        if !w.is_finite() || w < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "SABR negative total variance at K={target_strike:.4}, T={slice_expiry:.6}: w={w:.6}"
            )));
        }
        Ok(w)
    };

    interpolate_total_variance(
        "SABR",
        target_expiry,
        target_strike,
        params,
        slice_total_variance,
        extrapolation,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::quotes::QuoteId;
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_models::volatility::sabr::SabrParameters;
    use time::Month;

    fn params(alpha: f64, beta: f64, nu: f64, rho: f64) -> SabrParameters {
        SabrParameters::new(alpha, beta, nu, rho, None).expect("unshifted Black SABR fixture")
    }

    #[test]
    fn interpolate_total_variance_out_of_bounds_errors_by_default() {
        let mut map = BTreeMap::new();
        map.insert(OrderedF64(1.0), params(0.10, 0.5, 0.30, -0.20));
        map.insert(OrderedF64(2.0), params(0.20, 0.5, 0.40, -0.10));
        let forward_fn = |_t: f64| Ok(100.0);

        let err = interpolate_total_variance_vol(
            0.5,
            100.0,
            &forward_fn,
            &map,
            FittedExpiryExtrapolation::Error,
        )
        .expect_err("out-of-bounds should error");
        assert!(err.to_string().contains("out of bounds"));
    }

    #[test]
    fn interpolate_total_variance_out_of_bounds_clamps_when_configured() {
        let p1 = params(0.10, 0.5, 0.30, -0.20);
        let p2 = params(0.20, 0.5, 0.40, -0.10);
        let mut map = BTreeMap::new();
        map.insert(OrderedF64(1.0), p1);
        map.insert(OrderedF64(2.0), p2);
        let forward_fn = |_t: f64| Ok(100.0);
        let strike = 100.0;

        let left = interpolate_total_variance_vol(
            0.5,
            strike,
            &forward_fn,
            &map,
            FittedExpiryExtrapolation::FlatTotalVariance,
        )
        .expect("clamp-left");
        assert!(
            (left - 0.01424079175109775).abs() < 1e-12,
            "left clamp should hold the front-slice total variance"
        );

        let right = interpolate_total_variance_vol(
            3.0,
            strike,
            &forward_fn,
            &map,
            FittedExpiryExtrapolation::FlatTotalVariance,
        )
        .expect("clamp-right");
        assert!(
            (right - 0.01675573458550833).abs() < 1e-12,
            "right clamp should hold the back-slice total variance"
        );
    }

    #[test]
    fn interpolate_total_variance_matches_calibrated_knots() {
        let p1 = params(0.10, 0.5, 0.30, -0.20);
        let p2 = params(0.20, 0.5, 0.50, 0.10);
        let mut map = BTreeMap::new();
        map.insert(OrderedF64(1.0), p1);
        map.insert(OrderedF64(2.0), p2);
        // 80-digit Decimal exact CEV distance and Hagan midpoint correction
        // (MODELS-ANALYTIC-13) using the forward knots F(t)=100 exp(.01t+.09t²).
        let forwards: BTreeMap<OrderedF64, f64> = [
            (OrderedF64::from(1.0), 110.51709180756477),
            (OrderedF64::from(2.0), 146.22845894342245),
        ]
        .into();
        let forward_fn = |t: f64| Ok(forwards[&OrderedF64::from(t)]);
        let strike = 95.0;

        let at_t1 = interpolate_total_variance_vol(
            1.0,
            strike,
            &forward_fn,
            &map,
            FittedExpiryExtrapolation::Error,
        )
        .expect("knot t=1");
        let expected_t1 = 0.021881028648732623;
        assert!(
            (at_t1 - expected_t1).abs() < 1e-12,
            "exact match at t=1: got {at_t1}, expected {expected_t1}"
        );

        let at_t2 = interpolate_total_variance_vol(
            2.0,
            strike,
            &forward_fn,
            &map,
            FittedExpiryExtrapolation::Error,
        )
        .expect("knot t=2");
        let expected_t2 = 0.06901125832640538;
        assert!(
            (at_t2 - expected_t2).abs() < 1e-12,
            "exact match at t=2: got {at_t2}, expected {expected_t2}"
        );
    }

    /// Linear interpolation of `w = σ²T` at a fixed absolute strike must stay
    /// calendar-monotone when the calibrated slices themselves are, even if
    /// the forward is non-flat (`F(T₁) ≠ F(T₂)`).
    #[test]
    fn interpolate_total_variance_preserves_calendar_monotonicity() {
        let t1 = 0.5_f64;
        let t2 = 1.5_f64;
        let t3 = 3.0_f64;
        // β = 1 keeps ATM vol ≈ α (independent of F), so a non-flat forward
        // cannot hide a calendar violation behind CEV backbone drift.
        let p1 = params(0.25, 1.0, 0.20, -0.20);
        let p2 = params(0.22, 1.0, 0.18, -0.15);
        let p3 = params(0.20, 1.0, 0.16, -0.10);
        let mut map = BTreeMap::new();
        map.insert(OrderedF64(t1), p1);
        map.insert(OrderedF64(t2), p2);
        map.insert(OrderedF64(t3), p3);

        // Independent annual vols for T=.50 through 3.00 in .05 steps,
        // then strikes 80,95,103,115,135. F(t)=100 exp(.01t+.09t²).
        // QuantLib sabrVolatility evaluated on each slice.
        // Linear interpolation of total variance at each fixed strike.
        let forwards: BTreeMap<OrderedF64, f64> = [
            (OrderedF64::from(0.5), 102.78816151072527),
            (OrderedF64::from(1.5), 124.2965429507731),
            (OrderedF64::from(3.0), 231.6366976781092),
        ]
        .into();
        let forward_fn = |t: f64| Ok(forwards[&OrderedF64::from(t)]);

        let rows: Vec<[f64; 6]> =
            serde_json::from_str(include_str!("../../tests/fixtures/vol_calendar.json"))
                .expect("calendar grid");
        assert_eq!(rows.len(), 51);
        for [t, a, b, c, d, e] in rows {
            for (strike, expected) in [(80., a), (95., b), (103., c), (115., d), (135., e)] {
                let vol = interpolate_total_variance_vol(
                    t,
                    strike,
                    &forward_fn,
                    &map,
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

    fn date(year: i32, month: Month, day: u8) -> Date {
        Date::from_calendar_date(year, month, day).expect("valid date")
    }

    #[test]
    fn vol_surface_params_reject_noncanonical_model() {
        let base_date = date(2025, Month::January, 2);
        let params = VolSurfaceParams {
            sabr_controls: finstack_quant_models::volatility::sabr::SabrFitControls {
                residual_tolerance: 1e-12,
                step_tolerance: 1e-12,
                max_iterations: 2000,
                nu_bounds: [0.001, 2.0],
                rho_bounds: [-0.99, 0.99],
            },
            sabr_mode: finstack_quant_models::volatility::sabr::SabrFitMode::Free,
            vol_surface_id: "SPX-VOL".to_string(),
            base_date,
            underlying_ticker: "SPX".to_string(),
            discount_curve_id: None,
            beta: 0.5,
            target_expiries: vec![0.5],
            target_strikes: vec![90.0, 100.0, 110.0],
            spot_override: Some(100.0),
            dividend_yield_override: Some(0.0),
            expiry_extrapolation: FittedExpiryExtrapolation::FlatTotalVariance,
        };

        let mut json = serde_json::to_value(params).expect("serialize params");
        json["model"] = serde_json::Value::String("SABR".to_string());
        assert!(serde_json::from_value::<VolSurfaceParams>(json).is_err());
    }

    #[test]
    fn vol_surface_fails_when_any_expiry_cannot_calibrate() {
        let base_date = date(2025, Month::January, 2);
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(base_date)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([(0.0, 1.0), (10.0, 0.80)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");
        let ctx = crate::test_support::spx_market()
            .insert(disc)
            .expect("insert market curve");

        let params = VolSurfaceParams {
            sabr_controls: finstack_quant_models::volatility::sabr::SabrFitControls {
                residual_tolerance: 1e-12,
                step_tolerance: 1e-12,
                max_iterations: 2000,
                nu_bounds: [0.001, 2.0],
                rho_bounds: [-0.99, 0.99],
            },
            sabr_mode: finstack_quant_models::volatility::sabr::SabrFitMode::Free,
            vol_surface_id: "SPX-VOL".to_string(),
            base_date,
            underlying_ticker: "SPX".to_string(),
            discount_curve_id: Some("USD-OIS".into()),
            beta: 0.5,
            target_expiries: vec![1.0, 2.0],
            target_strikes: vec![90.0, 100.0, 110.0],
            spot_override: None,
            dividend_yield_override: None,
            expiry_extrapolation: FittedExpiryExtrapolation::Error,
        };

        let expiry_1y = date(2026, Month::January, 2);
        let expiry_2y = date(2027, Month::January, 2);

        // One valid expiry (all strikes > 0), one invalid expiry (strike=0 triggers SABR error).
        let quotes = vec![
            MarketQuote::Vol(VolQuote::OptionVol {
                id: QuoteId::new("SPX-VOL-1Y-90"),
                underlying: "SPX".to_string().into(),
                expiry: expiry_1y,
                strike: 90.0,
                vol: 0.20,
            }),
            MarketQuote::Vol(VolQuote::OptionVol {
                id: QuoteId::new("SPX-VOL-1Y-100"),
                underlying: "SPX".to_string().into(),
                expiry: expiry_1y,
                strike: 100.0,
                vol: 0.19,
            }),
            MarketQuote::Vol(VolQuote::OptionVol {
                id: QuoteId::new("SPX-VOL-1Y-110"),
                underlying: "SPX".to_string().into(),
                expiry: expiry_1y,
                strike: 110.0,

                vol: 0.18,
            }),
            MarketQuote::Vol(VolQuote::OptionVol {
                id: QuoteId::new("SPX-VOL-2Y-0"),
                underlying: "SPX".to_string().into(),
                expiry: expiry_2y,
                strike: 0.0,
                vol: 0.20,
            }),
            MarketQuote::Vol(VolQuote::OptionVol {
                id: QuoteId::new("SPX-VOL-2Y-100"),
                underlying: "SPX".to_string().into(),
                expiry: expiry_2y,
                strike: 100.0,
                vol: 0.19,
            }),
            MarketQuote::Vol(VolQuote::OptionVol {
                id: QuoteId::new("SPX-VOL-2Y-110"),
                underlying: "SPX".to_string().into(),
                expiry: expiry_2y,
                strike: 110.0,
                vol: 0.18,
            }),
        ];

        let config = CalibrationConfig::default();
        let err = solve(&params, &quotes, &ctx, &config)
            .expect_err("any failed expiry must abort the surface");
        let msg = err.to_string();
        assert!(
            msg.contains("SABR") || msg.contains("strike") || msg.contains("t="),
            "error should identify the failed expiry: {msg}"
        );
    }
}
