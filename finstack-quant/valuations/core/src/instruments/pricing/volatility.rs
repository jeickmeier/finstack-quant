//! Shared helpers for resolving volatility from overrides or a vol surface.
//!
//! The canonical pattern across surface-driven pricers is to first check whether
//! `MarketQuoteOverrides::implied_volatility` is set and, if so, use it as a flat
//! σ across tenor and strike. Otherwise, look up the surface at `(t, strike)`
//! with clamping at the grid edges.
//!
//! This module centralises that pattern so new pricers can opt in with a single
//! call and existing pricers can be migrated away from ad-hoc `if let Some(iv)`
//! blocks.

use crate::instruments::pricing_overrides::{MarketQuoteOverrides, VolSurfaceExtrapolation};
use crate::market::resolve_vol_source;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::VolSurfaceAxis;
use finstack_quant_core::money::fx::CurrencyPair;
use finstack_quant_core::{Error, Result};
use finstack_quant_models::volatility::{VolBoundary, VolPoint, VolSource, VolatilityConvention};

/// Map [`VolSurfaceExtrapolation`] to the underlying volatility source boundary policy.
///
/// # Arguments
///
/// * `policy` - Instrument-level surface extrapolation policy (`Error` or `Clamp`).
#[inline]
pub const fn vol_boundary(policy: VolSurfaceExtrapolation) -> VolBoundary {
    match policy {
        VolSurfaceExtrapolation::Error => VolBoundary::Strict,
        VolSurfaceExtrapolation::Clamp => VolBoundary::Flat,
    }
}

/// Compute a displaced coordinate (`value + displacement`) for shifted Black
/// evaluation, rejecting overflow or non-positive results.
///
/// # Arguments
///
/// * `value` - Undisplaced forward or strike coordinate.
/// * `displacement` - Additive shift applied to `value` before lognormal evaluation.
/// * `label` - Coordinate label included in validation errors.
#[inline]
pub fn checked_displaced_coordinate(value: f64, displacement: f64, label: &str) -> Result<f64> {
    let displaced = value + displacement;
    if !value.is_finite() || !displacement.is_finite() || !displaced.is_finite() || displaced <= 0.0
    {
        return Err(Error::Validation(format!(
            "displaced {label} ({value} + {displacement} = {displaced}) must be finite and strictly positive"
        )));
    }
    Ok(displaced)
}

/// Validate that a resolved volatility quote is finite and non-negative.
///
/// # Arguments
///
/// * `sigma` - Volatility quote to check in the caller's volatility unit.
pub fn validate_sigma(sigma: f64) -> Result<f64> {
    if sigma.is_finite() && sigma >= 0.0 {
        Ok(sigma)
    } else {
        Err(Error::Validation(format!(
            "volatility must be finite and non-negative, got {sigma}"
        )))
    }
}

/// Resolve unshifted Black volatility for equity/FX-style surface consumers.
///
/// Uses `overrides.implied_volatility` alone when present, otherwise queries the
/// volatility surface at `(t, strike)` under `extrapolation`. When `dates` is
/// supplied and the surface carries an `expiry_clock`, verifies that the clock
/// reference date matches `as_of` and bridges the source volatility to the
/// consumer's `model_time` clock by preserving total variance:
/// `σ_model = σ_source * sqrt(t_source / model_time)`.
///
/// # Arguments
///
/// * `overrides` - Instrument-level market quote overrides (explicit `implied_volatility` wins).
/// * `curves` - Market context holding volatility surfaces.
/// * `vol_surface_id` - Identifier of the target volatility surface.
/// * `t` - Time to expiry in years on the consumer's model clock.
/// * `strike` - Option strike in the surface's quoted strike units.
/// * `extrapolation` - Boundary policy when `(expiry, strike)` falls outside the surface grid.
/// * `dates` - Optional `(as_of, expiry)` pair enabling dated source-clock validation and
///   integrated-variance bridging when the source declares an `expiry_clock`.
#[inline]
pub fn resolve_sigma_at(
    overrides: &MarketQuoteOverrides,
    curves: &MarketContext,
    vol_surface_id: &str,
    t: f64,
    strike: f64,
    extrapolation: VolSurfaceExtrapolation,
    dates: Option<(Date, Date)>,
) -> Result<f64> {
    if let Some(sigma) = overrides.implied_volatility {
        return validate_sigma(sigma);
    }

    let boundary = vol_boundary(extrapolation);
    let source = resolve_vol_source(curves, vol_surface_id)?;
    let (query_t, clock_bridge) = match &source {
        VolSource::Cube(_) => {
            return Err(Error::Validation(format!(
                "SABR cube '{}' requires a finite positive underlying tenor",
                source.get_id()
            )));
        }
        VolSource::Surface(surface) => {
            surface.require_secondary_axis(VolSurfaceAxis::Strike)?;
            if let (Some(clock), Some((as_of, expiry))) = (surface.expiry_clock(), dates) {
                if clock.get_reference_date() != as_of {
                    return Err(Error::Validation(format!(
                        "volatility surface '{}' expiry_clock reference_date {} does not match valuation as_of {}",
                        vol_surface_id,
                        clock.get_reference_date(),
                        as_of
                    )));
                }
                if !t.is_finite() || t <= 0.0 {
                    return Err(Error::Validation(format!(
                        "model time must be finite and positive for variance bridge, got {t}"
                    )));
                }
                let t_source = clock.expiry_time(expiry)?;
                if !t_source.is_finite() || t_source <= 0.0 {
                    return Err(Error::Validation(format!(
                        "volatility surface '{}' expiry_clock mapped {} -> {} to non-positive time {t_source}",
                        vol_surface_id, as_of, expiry
                    )));
                }
                (t_source, Some(t_source))
            } else {
                (t, None)
            }
        }
        VolSource::FxDelta(_) | VolSource::CubeExpirySlice(_) => (t, None),
    };

    let quote = source
        .quote(
            VolPoint::Strike {
                expiry: query_t,
                strike,
            },
            boundary,
        )?
        .require_convention(VolatilityConvention::Lognormal)?;
    let sigma_source = validate_sigma(quote.sigma)?;
    match clock_bridge {
        Some(t_source) if sigma_source != 0.0 && !t_source.total_cmp(&t).is_eq() => {
            validate_sigma(sigma_source * (t_source.sqrt() / t.sqrt()))
        }
        _ => Ok(sigma_source),
    }
}

/// Qualified FX option volatility lookup parameters (`ADR 0045`, `CORE-MARKET-15`).
pub struct FxVolatilityRequest<'a> {
    /// Instrument-level quote overrides (`implied_volatility` short-circuits unused `FxDeltaVolSurface` lookup).
    pub overrides: &'a MarketQuoteOverrides,
    /// Market context holding volatility surfaces and delta-quoted FX surfaces.
    pub curves: &'a MarketContext,
    /// Identifier of the target `VolSurface` or `FxDeltaVolSurface`.
    pub vol_surface_id: &'a str,
    /// Ordered instrument FX currency pair (`base / quote`, strike and forward in `quote` per `base`).
    pub pair: CurrencyPair,
    /// Valuation anchor date (`as_of`).
    pub as_of: Date,
    /// Contractual option expiration calendar date (`expiry > as_of` for active pricing).
    pub expiry: Date,
    /// Strictly positive remaining option time in years on the instrument/model clock.
    pub model_time: f64,
    /// Positive absolute FX strike in quote currency per unit of base.
    pub strike: f64,
    /// Strictly positive delivery-aligned FX forward in `quote` per `base`.
    pub forward: f64,
    /// Relative error limit in (0,1) for the smaller forward-delta tail when inverting smile pillars.
    pub delta_rel_tol: f64,
    /// Boundary policy applied when `(expiry, strike)` or `(expiry, delta)` falls outside the surface grid.
    pub extrapolation: VolSurfaceExtrapolation,
}

fn resolve_clocked_fx_sigma(
    source: &VolSource,
    label: &str,
    clock: &finstack_quant_core::dates::VolatilityClock,
    request: &FxVolatilityRequest<'_>,
) -> Result<f64> {
    if clock.get_reference_date() != request.as_of {
        return Err(Error::Validation(format!(
            "{label} '{}' expiry_clock reference_date {} does not match valuation as_of {}",
            request.vol_surface_id,
            clock.get_reference_date(),
            request.as_of
        )));
    }
    let t_source = clock.expiry_time(request.expiry)?;
    if !t_source.is_finite() || t_source <= 0.0 {
        return Err(Error::Validation(format!(
            "{label} '{}' expiry_clock mapped {} -> {} to non-positive time {t_source}",
            request.vol_surface_id, request.as_of, request.expiry
        )));
    }
    let sigma_source = fx_sigma(source, request, t_source)?;
    if sigma_source == 0.0 || t_source.total_cmp(&request.model_time).is_eq() {
        Ok(sigma_source)
    } else {
        validate_sigma(sigma_source * (t_source.sqrt() / request.model_time.sqrt()))
    }
}

fn fx_sigma(source: &VolSource, request: &FxVolatilityRequest<'_>, expiry: f64) -> Result<f64> {
    let strike = request.strike;
    let point = match source {
        VolSource::FxDelta(_) => VolPoint::FxDelta {
            expiry,
            strike,
            forward: request.forward,
            delta_rel_tol: request.delta_rel_tol,
        },
        VolSource::Surface(_) => VolPoint::Strike { expiry, strike },
        _ => {
            return Err(Error::Validation(
                "FX pricing requires a strike surface or FX delta smile".into(),
            ));
        }
    };
    let quote = source
        .quote(point, vol_boundary(request.extrapolation))?
        .require_convention(VolatilityConvention::Lognormal)?;
    validate_sigma(quote.sigma)
}

/// Resolve unshifted Black volatility for FX consumers using an explicit currency pair,
/// source calibration clock, and delivery-aligned forward rate.
///
/// # Arguments
///
/// * `request` - Qualified FX volatility lookup parameters specifying the market context,
///   surface identifier, currency pair, valuation/expiry dates, model clock time, strike,
///   and delivery-aligned forward rate.
#[inline]
pub fn resolve_fx_sigma(request: FxVolatilityRequest<'_>) -> Result<f64> {
    if let Some(sigma) = request.overrides.implied_volatility {
        return validate_sigma(sigma);
    }

    if !request.model_time.is_finite() || request.model_time <= 0.0 {
        return Err(Error::Validation(format!(
            "FX model time must be finite and positive, got {}",
            request.model_time
        )));
    }
    if !request.strike.is_finite() || request.strike <= 0.0 {
        return Err(Error::Validation(format!(
            "FX strike must be finite and strictly positive, got {}",
            request.strike
        )));
    }
    if !request.forward.is_finite() || request.forward <= 0.0 {
        return Err(Error::Validation(format!(
            "FX delivery forward must be finite and positive, got {}",
            request.forward
        )));
    }

    let source = resolve_vol_source(request.curves, request.vol_surface_id)?;
    match &source {
        VolSource::FxDelta(surface) => {
            if surface.pair() != request.pair {
                return Err(Error::Validation(format!(
                    "FX delta surface '{}' has currency pair {}, expected {}",
                    request.vol_surface_id,
                    surface.pair(),
                    request.pair
                )));
            }
            let clock = surface.expiry_clock().ok_or_else(|| {
                Error::Validation(format!(
                    "FX delta surface '{}' requires an explicit expiry_clock for dated valuation",
                    request.vol_surface_id
                ))
            })?;
            resolve_clocked_fx_sigma(&source, "FX delta surface", clock, &request)
        }
        VolSource::Surface(surface) => {
            surface.require_secondary_axis(VolSurfaceAxis::Strike)?;
            if let Some(clock) = surface.expiry_clock() {
                resolve_clocked_fx_sigma(&source, "volatility surface", clock, &request)
            } else {
                fx_sigma(&source, &request, request.model_time)
            }
        }
        VolSource::Cube(_) | VolSource::CubeExpirySlice(_) => Err(Error::Validation(
            "FX pricing requires a strike surface or FX delta smile".into(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{DayCount, DayCountContextState, VolatilityClock};
    use finstack_quant_core::market_data::surfaces::VolQuoteType;
    use finstack_quant_core::market_data::surfaces::{
        FxDeltaVolSurface, VolInterpolationMode, VolSurface,
    };
    use time::macros::date;

    #[test]
    fn scalar_override_leaves_an_incompatible_shifted_surface_inactive() {
        let surface = VolSurface::builder("SHIFT")
            .expiries(&[1.0])
            .secondary_values(&[0.01])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::ShiftedBlackLognormal)
            .displacements(&[0.02])
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.20])
            .build()
            .expect("shifted surface");
        let market = MarketContext::new().insert_surface(surface);
        let scalar = MarketQuoteOverrides {
            implied_volatility: Some(0.17),
            ..Default::default()
        };
        assert_eq!(
            resolve_sigma_at(
                &scalar,
                &market,
                "SHIFT",
                1.0,
                0.01,
                VolSurfaceExtrapolation::Error,
                None,
            )
            .expect("scalar override"),
            0.17
        );
        assert!(
            resolve_sigma_at(
                &MarketQuoteOverrides::default(),
                &market,
                "SHIFT",
                1.0,
                0.01,
                VolSurfaceExtrapolation::Error,
                None,
            )
            .is_err()
        );
    }

    #[test]
    fn strike_only_resolver_rejects_black_tenor_surface() {
        let surface = VolSurface::builder("TENOR-VOL")
            .expiries(&[1.0])
            .secondary_values(&[2.0, 10.0])
            .secondary_axis(VolSurfaceAxis::Tenor)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.2, 0.4])
            .build()
            .expect("surface");
        let market = MarketContext::new().insert_surface(surface);
        let error = resolve_sigma_at(
            &MarketQuoteOverrides::default(),
            &market,
            "TENOR-VOL",
            1.0,
            100.0,
            VolSurfaceExtrapolation::Error,
            None,
        )
        .expect_err("a strike-only API cannot select an underlying tenor");
        assert!(error.to_string().contains("secondary axis"));
        let overrides = MarketQuoteOverrides {
            implied_volatility: Some(0.31),
            ..Default::default()
        };
        assert_eq!(
            resolve_sigma_at(
                &overrides,
                &market,
                "TENOR-VOL",
                1.0,
                100.0,
                VolSurfaceExtrapolation::Error,
                None,
            )
            .unwrap(),
            0.31
        );
    }

    #[test]
    fn strike_only_resolver_does_not_clamp_a_missing_sabr_tenor() {
        use finstack_quant_core::market_data::surfaces::{SabrParameterData, VolCube};

        let node = SabrParameterData::new(0.2, 1.0, 0.0, -0.25, Some(0.02)).expect("SABR node");
        let cube = VolCube::from_grid("CUBE", &[1.0], &[5.0], &[node], &[0.03]).expect("cube");
        let market = MarketContext::new().insert_vol_cube(cube);
        let error = resolve_sigma_at(
            &MarketQuoteOverrides::default(),
            &market,
            "CUBE",
            1.0,
            0.03,
            VolSurfaceExtrapolation::Error,
            None,
        )
        .expect_err("a strike-only option cannot query a swaption tenor");
        assert!(
            error.to_string().contains("positive underlying tenor"),
            "{error}"
        );

        let scalar_override = MarketQuoteOverrides {
            implied_volatility: Some(0.2),
            ..Default::default()
        };
        assert_eq!(
            resolve_sigma_at(
                &scalar_override,
                &market,
                "CUBE",
                1.0,
                0.03,
                VolSurfaceExtrapolation::Error,
                None,
            )
            .expect("explicit strike-only quote"),
            0.2
        );
    }

    #[test]
    fn explicit_implied_volatility_wins_without_surface_lookup() {
        let overrides = MarketQuoteOverrides {
            implied_volatility: Some(0.31),
            ..Default::default()
        };

        let sigma = resolve_sigma_at(
            &overrides,
            &MarketContext::new(),
            "MISSING-VOL",
            1.0,
            100.0,
            VolSurfaceExtrapolation::Error,
            None,
        )
        .expect("explicit vol should not require a surface");

        assert_eq!(sigma, 0.31);
    }

    #[test]
    fn missing_implied_volatility_interpolates_from_surface() {
        let surface = VolSurface::builder("EQ-VOL")
            .expiries(&[1.0])
            .secondary_values(&[90.0, 110.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.20, 0.30])
            .build()
            .expect("surface");
        let market = MarketContext::new().insert_surface(surface);

        let sigma = resolve_sigma_at(
            &MarketQuoteOverrides::default(),
            &market,
            "EQ-VOL",
            1.0,
            100.0,
            VolSurfaceExtrapolation::Error,
            None,
        )
        .expect("surface vol should resolve");

        assert!(
            (sigma - 0.25).abs() < 1e-12,
            "expected interpolated surface vol, got {sigma}"
        );
    }

    #[test]
    fn resolve_sigma_at_honors_extrapolation_policy_and_variance_bridge() {
        let as_of = date!(2025 - 01 - 01);
        let expiry = date!(2026 - 01 - 01); // 365 days
        let clock = VolatilityClock::new(as_of, DayCount::Act360, DayCountContextState::default())
            .expect("ACT/360 source clock");
        let surface = VolSurface::builder("EQ-BRIDGE")
            .expiries(&[0.5, 1.5])
            .secondary_values(&[90.0, 110.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiry_clock(clock)
            .row(&[0.20, 0.20])
            .row(&[0.20, 0.20])
            .build()
            .expect("surface");
        let market = MarketContext::new().insert_surface(surface);

        // Record 02 independent review example: 20% ACT/360 over 365 days carries
        // total variance 0.04055555555555556 -> ACT/365F sigma = sqrt(0.04055555555555556).
        let bridged = resolve_sigma_at(
            &MarketQuoteOverrides::default(),
            &market,
            "EQ-BRIDGE",
            1.0,
            100.0,
            VolSurfaceExtrapolation::Error,
            Some((as_of, expiry)),
        )
        .expect("in-domain bridged sigma");
        let expected = 0.201_384_099_559_909_5;
        assert!(
            (bridged - expected).abs() < 1e-12,
            "got {bridged}, expected {expected}"
        );

        // Out-of-bounds strike rejected under Error, clamped under Clamp.
        assert!(
            resolve_sigma_at(
                &MarketQuoteOverrides::default(),
                &market,
                "EQ-BRIDGE",
                1.0,
                150.0,
                VolSurfaceExtrapolation::Error,
                Some((as_of, expiry)),
            )
            .is_err()
        );
        let clamped = resolve_sigma_at(
            &MarketQuoteOverrides::default(),
            &market,
            "EQ-BRIDGE",
            1.0,
            150.0,
            VolSurfaceExtrapolation::Clamp,
            Some((as_of, expiry)),
        )
        .expect("clamped bridged sigma");
        assert!((clamped - expected).abs() < 1e-12);

        // Displaced coordinate overflow rejected explicitly.
        assert!(checked_displaced_coordinate(f64::MAX, f64::MAX, "forward").is_err());
        assert!(checked_displaced_coordinate(0.01, -0.02, "strike").is_err());
        assert_eq!(
            checked_displaced_coordinate(0.01, 0.02, "forward").expect("valid"),
            0.03
        );
    }

    fn fx_pair() -> CurrencyPair {
        CurrencyPair::new(Currency::EUR, Currency::USD).expect("valid pair")
    }

    fn flat_fx_delta_surface(clock: Option<VolatilityClock>) -> FxDeltaVolSurface {
        FxDeltaVolSurface::from_params(
            finstack_quant_core::market_data::surfaces::FxDeltaVolSurfaceParams {
                id: "EURUSD-DELTA".into(),
                pair: fx_pair(),
                expiries: vec![0.05, 0.25, 1.0],
                atm_vols: vec![0.20, 0.20, 0.20],
                rr_25d: vec![0.0, 0.0, 0.0],
                bf_25d: vec![0.0, 0.0, 0.0],
                rr_10d: None,
                bf_10d: None,
                expiry_clock: clock,
            },
        )
        .expect("valid fx delta surface")
    }

    #[test]
    fn fx_sigma_requires_clock_matching_as_of_and_matching_pair() {
        let as_of = date!(2025 - 01 - 02);
        let expiry = date!(2025 - 02 - 01); // 30 days
        let missing_clock = flat_fx_delta_surface(None);
        let market_missing = MarketContext::new().insert_fx_delta_vol_surface(missing_clock);
        assert!(
            resolve_fx_sigma(FxVolatilityRequest {
                delta_rel_tol: 1e-3,
                overrides: &MarketQuoteOverrides::default(),
                curves: &market_missing,
                vol_surface_id: "EURUSD-DELTA",
                pair: fx_pair(),
                as_of,
                expiry,
                model_time: 0.082_191_780_821_917_8,
                strike: 1.10,
                forward: 1.10,
                extrapolation: VolSurfaceExtrapolation::Error,
            })
            .is_err()
        );

        let wrong_ref_clock = VolatilityClock::new(
            date!(2025 - 01 - 03),
            DayCount::Act365F,
            DayCountContextState::default(),
        )
        .expect("clock");
        let stale_surface = flat_fx_delta_surface(Some(wrong_ref_clock));
        let market_stale = MarketContext::new().insert_fx_delta_vol_surface(stale_surface);
        assert!(
            resolve_fx_sigma(FxVolatilityRequest {
                delta_rel_tol: 1e-3,
                overrides: &MarketQuoteOverrides::default(),
                curves: &market_stale,
                vol_surface_id: "EURUSD-DELTA",
                pair: fx_pair(),
                as_of,
                expiry,
                model_time: 0.082_191_780_821_917_8,
                strike: 1.10,
                forward: 1.10,
                extrapolation: VolSurfaceExtrapolation::Error,
            })
            .is_err()
        );

        let good_clock =
            VolatilityClock::new(as_of, DayCount::Act365F, DayCountContextState::default())
                .expect("clock");
        let reversed_surface = FxDeltaVolSurface::from_params(
            finstack_quant_core::market_data::surfaces::FxDeltaVolSurfaceParams {
                id: "EURUSD-DELTA".into(),
                pair: CurrencyPair::new(Currency::USD, Currency::EUR).expect("pair"),
                expiries: vec![0.05, 0.25, 1.0],
                atm_vols: vec![0.20, 0.20, 0.20],
                rr_25d: vec![0.0, 0.0, 0.0],
                bf_25d: vec![0.0, 0.0, 0.0],
                rr_10d: None,
                bf_10d: None,
                expiry_clock: Some(good_clock),
            },
        )
        .expect("reversed");
        let market_reversed = MarketContext::new().insert_fx_delta_vol_surface(reversed_surface);
        assert!(
            resolve_fx_sigma(FxVolatilityRequest {
                delta_rel_tol: 1e-3,
                overrides: &MarketQuoteOverrides::default(),
                curves: &market_reversed,
                vol_surface_id: "EURUSD-DELTA",
                pair: fx_pair(),
                as_of,
                expiry,
                model_time: 0.082_191_780_821_917_8,
                strike: 1.10,
                forward: 1.10,
                extrapolation: VolSurfaceExtrapolation::Error,
            })
            .is_err()
        );
    }

    #[test]
    fn fx_sigma_applies_variance_bridge_and_override_skips_unused_fx_delta_surface() {
        let as_of = date!(2025 - 01 - 02);
        let expiry = date!(2025 - 02 - 01); // 30 days
        let clock = VolatilityClock::new(as_of, DayCount::Act365F, DayCountContextState::default())
            .expect("clock");
        let surface = flat_fx_delta_surface(Some(clock));
        let market = MarketContext::new().insert_fx_delta_vol_surface(surface);

        // Act/365F source sigma = 0.20 bridged onto Act/360 model clock.
        let model_time = 0.083_333_333_333_333_33;
        let bridged = resolve_fx_sigma(FxVolatilityRequest {
            delta_rel_tol: 1e-3,
            overrides: &MarketQuoteOverrides::default(),
            curves: &market,
            vol_surface_id: "EURUSD-DELTA",
            pair: fx_pair(),
            as_of,
            expiry,
            model_time,
            strike: 1.10,
            forward: 1.10,
            extrapolation: VolSurfaceExtrapolation::Error,
        })
        .expect("bridged sigma");
        // Equal 30-day variance at 20% ACT/365F, quoted as ACT/360 volatility.
        let expected = 0.198_625_413_264_568_3;
        assert!((bridged - expected).abs() < 1e-12);

        // Explicit implied_volatility does not inspect an unused FxDeltaVolSurface (even one missing a clock).
        let clockless = flat_fx_delta_surface(None);
        let market_clockless = MarketContext::new().insert_fx_delta_vol_surface(clockless);
        let overrides = MarketQuoteOverrides {
            implied_volatility: Some(0.18),
            ..Default::default()
        };
        let overridden = resolve_fx_sigma(FxVolatilityRequest {
            delta_rel_tol: 1e-3,
            overrides: &overrides,
            curves: &market_clockless,
            vol_surface_id: "EURUSD-DELTA",
            pair: CurrencyPair::new(Currency::USD, Currency::EUR).expect("pair"),
            as_of,
            expiry,
            model_time,
            strike: 1.10,
            forward: 1.10,
            extrapolation: VolSurfaceExtrapolation::Error,
        })
        .expect("scalar override must not inspect unused FxDeltaVolSurface");
        assert_eq!(overridden, 0.18);
    }

    #[test]
    fn clocked_vol_surface_validates_as_of_and_applies_variance_bridge() {
        let as_of = date!(2025 - 01 - 02);
        let expiry = date!(2025 - 02 - 01); // 30 days
        let pair = CurrencyPair::new(Currency::USD, Currency::EUR).expect("pair");
        let model_time = 0.083_333_333_333_333_33;

        let wrong_clock = VolatilityClock::new(
            date!(2025 - 01 - 01),
            DayCount::Act365F,
            DayCountContextState::default(),
        )
        .expect("clock");
        let mismatched = VolSurface::builder("EURUSD-VOL")
            .expiries(&[0.082_191_780_821_917_8])
            .secondary_values(&[1.10])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiry_clock(wrong_clock)
            .row(&[0.20])
            .build()
            .expect("surface");
        let err = resolve_fx_sigma(FxVolatilityRequest {
            delta_rel_tol: 1e-3,
            overrides: &MarketQuoteOverrides::default(),
            curves: &MarketContext::new().insert_surface(mismatched),
            vol_surface_id: "EURUSD-VOL",
            pair,
            as_of,
            expiry,
            model_time,
            strike: 1.10,
            forward: 1.10,
            extrapolation: VolSurfaceExtrapolation::Error,
        })
        .expect_err("clock reference_date mismatch must fail");
        assert!(err.to_string().contains("reference_date"));

        let matching_clock =
            VolatilityClock::new(as_of, DayCount::Act365F, DayCountContextState::default())
                .expect("clock");
        let clocked = VolSurface::builder("EURUSD-VOL")
            .expiries(&[0.082_191_780_821_917_8])
            .secondary_values(&[1.10])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiry_clock(matching_clock)
            .row(&[0.20])
            .build()
            .expect("surface");
        let bridged = resolve_fx_sigma(FxVolatilityRequest {
            delta_rel_tol: 1e-3,
            overrides: &MarketQuoteOverrides::default(),
            curves: &MarketContext::new().insert_surface(clocked),
            vol_surface_id: "EURUSD-VOL",
            pair,
            as_of,
            expiry,
            model_time,
            strike: 1.10,
            forward: 1.10,
            extrapolation: VolSurfaceExtrapolation::Error,
        })
        .expect("variance-bridged surface vol");
        // Equal 30-day variance at 20% ACT/365F, quoted as ACT/360 volatility.
        let expected = 0.198_625_413_264_568_3;
        assert!((bridged - expected).abs() < 1e-12);
    }

    #[test]
    fn fx_sigma_honors_explicit_extrapolation_policy() {
        let as_of = date!(2025 - 01 - 02);
        let expiry = date!(2025 - 02 - 01); // 30 days
        let pair = CurrencyPair::new(Currency::USD, Currency::EUR).expect("pair");
        let surface = VolSurface::builder("EURUSD-BOUND")
            .expiries(&[0.5, 1.0])
            .secondary_values(&[1.05, 1.15])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.18, 0.22])
            .row(&[0.19, 0.23])
            .build()
            .expect("surface");
        let market = MarketContext::new().insert_surface(surface);

        assert!(
            resolve_fx_sigma(FxVolatilityRequest {
                delta_rel_tol: 1e-3,
                overrides: &MarketQuoteOverrides::default(),
                curves: &market,
                vol_surface_id: "EURUSD-BOUND",
                pair,
                as_of,
                expiry,
                model_time: 0.25, // below min expiry 0.5
                strike: 1.10,
                forward: 1.10,
                extrapolation: VolSurfaceExtrapolation::Error,
            })
            .is_err(),
            "Error extrapolation must reject out-of-range expiry"
        );
        let clamped = resolve_fx_sigma(FxVolatilityRequest {
            delta_rel_tol: 1e-3,
            overrides: &MarketQuoteOverrides::default(),
            curves: &market,
            vol_surface_id: "EURUSD-BOUND",
            pair,
            as_of,
            expiry,
            model_time: 0.25,
            strike: 1.10,
            forward: 1.10,
            extrapolation: VolSurfaceExtrapolation::Clamp,
        })
        .expect("Clamp extrapolation must accept out-of-range expiry");
        assert!((clamped - 0.20).abs() < 1e-12);
    }
}
