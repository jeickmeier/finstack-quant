//! Interest-rate option volatility models and quote resolution.

use finstack_quant_core::dates::VolatilityClock;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{VolQuoteType, VolSurfaceAxis};
use finstack_quant_core::{Error, Result};
use finstack_quant_models::volatility::{VolBoundary, VolPoint, VolSource, VolatilityConvention};
use finstack_quant_valuations_core::instruments::pricing::volatility::validate_sigma;
use finstack_quant_valuations_core::instruments::pricing_overrides::MarketQuoteOverrides;
use finstack_quant_valuations_core::market::resolve_vol_source;

/// Convention required of one rate-volatility source.
#[derive(Debug, Clone, Copy)]
pub enum QuoteSelection {
    /// Take the stored grid convention. A SABR cube has no stored output family.
    Stored,
    /// Require the complete convention, including an exact displacement if present.
    Exact(VolatilityConvention),
    /// Require shifted Black and retain the source's actual signed displacement.
    ShiftedBlack,
}

/// Coordinates and pricing convention for one volatility resolution.
pub struct VolatilityRequest {
    /// Positive option time in years.
    pub expiry: f64,
    /// Underlying contract tenor in years when required by the selected source.
    pub tenor: Option<f64>,
    /// Strike in the source's quoted units.
    pub strike: f64,
    /// Required units and, if elected, a displacement assertion.
    pub convention: QuoteSelection,
    /// Whether to use the source's clamped lookup.
    pub clamp: bool,
    /// Required expiry clock for a dated, source-backed SABR cube lookup.
    /// The cube must declare the same reference date, day count and context.
    /// Numeric lookups omit this requirement.
    pub required_cube_clock: Option<VolatilityClock>,
}

/// One validated quote together with the convention needed by prices and Greeks.
#[derive(Clone, Copy)]
pub struct ResolvedVolatility {
    /// Validated implied volatility magnitude in the quote convention.
    pub sigma: f64,
    /// Resolved quote convention (lognormal, shifted lognormal, or normal).
    pub convention: VolatilityConvention,
}

impl ResolvedVolatility {
    pub(crate) fn greeks(
        self,
        forward: f64,
        strike: f64,
        expiry: f64,
        side: finstack_quant_models::types::OptionType,
    ) -> Result<finstack_quant_models::closed_form::ForwardGreeks> {
        use finstack_quant_models::closed_form::{
            bachelier_greeks, black_shifted_greeks, black76_greeks,
        };
        let bundle = match self.convention {
            VolatilityConvention::Normal => {
                bachelier_greeks(forward, strike, self.sigma, expiry, side)
            }
            VolatilityConvention::Lognormal => {
                black76_greeks(forward, strike, self.sigma, expiry, side)
            }
            VolatilityConvention::ShiftedLognormal { shift } => {
                black_shifted_greeks(forward, strike, self.sigma, expiry, shift, side)
            }
        }?;
        bundle.ok_or_else(|| {
            Error::Validation(
                "live option quote Greeks are unavailable at zero volatility or expiry".into(),
            )
        })
    }

    /// Validate and transform both model coordinates using the resolved shift.
    ///
    /// # Arguments
    ///
    /// * `forward` - Forward swap or caplet rate in decimal units.
    /// * `strike` - Contractual strike rate in decimal units.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if either input is non-finite or if the displaced
    /// forward or strike is non-positive under a lognormal convention.
    pub fn model_rates(self, forward: f64, strike: f64) -> Result<(f64, f64)> {
        if !forward.is_finite() || !strike.is_finite() {
            return Err(Error::Validation(
                "option forward and strike must be finite".to_owned(),
            ));
        }
        let shift = match self.convention {
            VolatilityConvention::Normal => return Ok((forward, strike)),
            VolatilityConvention::Lognormal => 0.0,
            VolatilityConvention::ShiftedLognormal { shift } => shift,
        };
        let (forward, strike) = (forward + shift, strike + shift);
        if !shift.is_finite()
            || !forward.is_finite()
            || !strike.is_finite()
            || forward <= 0.0
            || strike <= 0.0
        {
            return Err(Error::Validation(format!(
                "Black pricing requires positive forward and strike after displacement {shift}: forward={forward}, strike={strike}"
            )));
        }
        Ok((forward, strike))
    }
}

/// Resolve the active quote, retaining units and displacement throughout pricing.
///
/// # Arguments
///
/// * `overrides` - Optional explicit implied volatility in the selected quote convention.
/// * `curves` - Market context containing computational volatility sources.
/// * `vol_surface_id` - Identifier used to resolve the active volatility source.
/// * `request` - Model coordinates, convention and lookup policy. Dated SABR
///   consumers also specify their required source expiry clock.
///
/// # Errors
///
/// Returns an error when the source cannot be resolved, the quote conventions
/// or required cube clock disagree, or the selected quote is invalid.
pub fn resolve_volatility(
    overrides: &MarketQuoteOverrides,
    curves: &MarketContext,
    vol_surface_id: &str,
    request: VolatilityRequest,
) -> Result<ResolvedVolatility> {
    if let (Some(sigma), QuoteSelection::Exact(convention)) =
        (overrides.implied_volatility, request.convention)
    {
        return Ok(ResolvedVolatility {
            sigma: validate_sigma(sigma)?,
            convention,
        });
    }
    if overrides.implied_volatility.is_some()
        && matches!(request.convention, QuoteSelection::ShiftedBlack)
    {
        return Err(Error::Validation(
            "shifted Black scalar volatility requires an explicit displacement".into(),
        ));
    }
    let source = resolve_vol_source(curves, vol_surface_id)?;
    let expiry = request.expiry;
    let strike = request.strike;
    let tenor = || {
        request.tenor.ok_or_else(|| {
            Error::Validation(format!(
                "volatility source '{}' requires a finite positive underlying tenor",
                source.get_id()
            ))
        })
    };
    let point = match &source {
        VolSource::Cube(cube) => {
            if let Some(required_clock) = &request.required_cube_clock {
                let clock = cube.expiry_clock().ok_or_else(|| {
                    Error::Validation(format!(
                        "SABR cube '{}' requires an explicit expiry_clock for dated valuation",
                        cube.id()
                    ))
                })?;
                if clock != required_clock {
                    return Err(Error::Validation(format!(
                        "SABR cube '{}' expiry_clock {clock:?} does not match the required model clock {required_clock:?}",
                        cube.id()
                    )));
                }
            }
            let tenor = tenor()?;
            let output = match request.convention {
                QuoteSelection::Exact(VolatilityConvention::Normal) => VolQuoteType::Normal,
                QuoteSelection::Exact(VolatilityConvention::Lognormal) => {
                    VolQuoteType::BlackLognormal
                }
                QuoteSelection::ShiftedBlack
                | QuoteSelection::Exact(VolatilityConvention::ShiftedLognormal { .. }) => {
                    VolQuoteType::ShiftedBlackLognormal
                }
                QuoteSelection::Stored => {
                    return Err(Error::Validation(
                        "SABR cube requires explicit output quote convention".into(),
                    ));
                }
            };
            VolPoint::Cube {
                expiry,
                tenor,
                strike,
                output,
            }
        }
        VolSource::Surface(surface) => match surface.secondary_axis() {
            VolSurfaceAxis::Strike => VolPoint::Strike { expiry, strike },
            VolSurfaceAxis::Tenor => VolPoint::Tenor {
                expiry,
                tenor: tenor()?,
            },
        },
        VolSource::CubeExpirySlice(_) => VolPoint::Slice {
            expiry,
            tenor: tenor()?,
            strike,
        },
        VolSource::FxDelta(_) => {
            return Err(Error::Validation(
                "interest-rate options cannot use an FX delta smile".into(),
            ));
        }
    };
    let boundary = if request.clamp {
        VolBoundary::Flat
    } else {
        VolBoundary::Strict
    };
    let quote = source.quote(point, boundary)?;
    match request.convention {
        QuoteSelection::Exact(convention) => {
            quote.require_convention(convention)?;
        }
        QuoteSelection::ShiftedBlack
            if !matches!(
                quote.convention,
                VolatilityConvention::ShiftedLognormal { .. }
            ) =>
        {
            return Err(Error::Validation(
                "shifted Black requires a displaced quote".into(),
            ));
        }
        QuoteSelection::Stored | QuoteSelection::ShiftedBlack => {}
    }
    Ok(ResolvedVolatility {
        sigma: validate_sigma(overrides.implied_volatility.unwrap_or(quote.sigma))?,
        convention: quote.convention,
    })
}
